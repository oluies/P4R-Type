//! The P4Runtime gRPC client.
//!
//! One deliberate departure from the Scala API: every operation returns a
//! `Result` carrying the target's error. There, `write`/`insert`/`modify`/
//! `delete` return a bare `bool`, while `setForwardingPipelineConfig` returns
//! an `Either` with the reasoning spelled out in its doc comment — "a pipeline
//! push is where a target reports what it actually objected to, and collapsing
//! that to a boolean throws away the only useful part". That argument is not
//! specific to pipeline pushes: a rejected table write names the field or the
//! arbitration problem too. So it is applied uniformly here.

use tokio::sync::mpsc;

use crate::matchfield::DecodeError;
use crate::proto::p4::config::v1::P4Info;
use crate::proto::p4::v1::{
    self as p4v1, Entity, ReadRequest, Uint128, Update, WriteRequest, entity::Entity as EntityKind,
    p4_runtime_client::P4RuntimeClient, set_forwarding_pipeline_config_request,
    stream_message_request, update::Type as UpdateType,
};
use crate::table::{FromPriority, Table, TableEntry, TableQuery};

/// Why a control-plane operation did not succeed.
#[derive(Debug)]
pub enum ClientError {
    /// The address is not a usable URI.
    BadAddress(String),
    /// The channel could not be established.
    Connect(tonic::transport::Error),
    /// The target rejected the call, and this is what it said.
    Rpc(tonic::Status),
    /// The target answered, but the entity could not be read back as the
    /// requested table's type.
    Decode(DecodeError),
    /// The target reported no pipeline config installed.
    NoPipelineConfig,
}

impl core::fmt::Display for ClientError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BadAddress(a) => write!(f, "not a usable target address: {a}"),
            Self::Connect(e) => write!(f, "cannot reach the target: {e}"),
            Self::Rpc(s) => write!(
                f,
                "target rejected the call: {} ({})",
                s.message(),
                s.code()
            ),
            Self::Decode(e) => write!(f, "target's reply does not fit the type: {e}"),
            Self::NoPipelineConfig => write!(f, "target has no forwarding pipeline installed"),
        }
    }
}

impl core::error::Error for ClientError {}

impl From<tonic::Status> for ClientError {
    fn from(s: tonic::Status) -> Self {
        Self::Rpc(s)
    }
}

impl From<DecodeError> for ClientError {
    fn from(e: DecodeError) -> Self {
        Self::Decode(e)
    }
}

/// A connection to one target device.
pub struct Chan {
    device_id: u64,
    election_id: Uint128,
    client: P4RuntimeClient<tonic::transport::Channel>,
    /// Holding the request sender is what keeps this controller primary.
    ///
    /// Arbitration is not a handshake that completes — a target treats the
    /// controller as gone when its `StreamChannel` closes, and then rejects
    /// writes from it. The Scala side gets this by accident: it hands the
    /// request observer to the stub and never drops it because nothing in that
    /// code path can. Here the sender has an owner, and it has to be this.
    _arbitration: mpsc::Sender<p4v1::StreamMessageRequest>,
}

impl Chan {
    /// Dials a target and wins arbitration as the primary controller.
    ///
    /// `device_id` is assigned by the controller and must be unique per
    /// controller, as on the Scala side.
    pub async fn connect(device_id: u64, addr: &str) -> Result<Self, ClientError> {
        let channel = tonic::transport::Channel::from_shared(addr.to_string())
            .map_err(|_| ClientError::BadAddress(addr.to_string()))?
            .connect()
            .await
            .map_err(ClientError::Connect)?;
        let mut client = P4RuntimeClient::new(channel);

        // Election id (0, 1), matching the Scala implementation. The same value
        // must be repeated on every write and on a pipeline push, or the target
        // rejects them as coming from a non-primary controller.
        let election_id = Uint128 { high: 0, low: 1 };

        let (tx, rx) = mpsc::channel(16);
        tx.send(p4v1::StreamMessageRequest {
            update: Some(stream_message_request::Update::Arbitration(
                p4v1::MasterArbitrationUpdate {
                    device_id,
                    election_id: Some(election_id),
                    ..Default::default()
                },
            )),
        })
        .await
        .expect("the receiver is alive, it has not been handed over yet");

        client
            .stream_channel(tokio_stream::wrappers::ReceiverStream::new(rx))
            .await?;

        Ok(Self {
            device_id,
            election_id,
            client,
            _arbitration: tx,
        })
    }

    pub fn device_id(&self) -> u64 {
        self.device_id
    }

    /// Writes one entity, with the update type the caller chose.
    ///
    /// Public because the Scala API exposes `write` too, but prefer
    /// [`Chan::insert`], [`Chan::modify`] and [`Chan::delete`].
    pub async fn write<T: Table>(
        &mut self,
        entry: &TableEntry<T>,
        update: UpdateType,
    ) -> Result<(), ClientError> {
        self.client
            .write(WriteRequest {
                device_id: self.device_id,
                election_id: Some(self.election_id),
                updates: vec![Update {
                    r#type: update as i32,
                    entity: Some(Entity {
                        entity: Some(EntityKind::TableEntry(entry.to_proto())),
                    }),
                }],
                ..Default::default()
            })
            .await?;
        Ok(())
    }

    pub async fn insert<T: Table>(&mut self, entry: &TableEntry<T>) -> Result<(), ClientError> {
        self.write(entry, UpdateType::Insert).await
    }

    pub async fn modify<T: Table>(&mut self, entry: &TableEntry<T>) -> Result<(), ClientError> {
        self.write(entry, UpdateType::Modify).await
    }

    pub async fn delete<T: Table>(&mut self, entry: &TableEntry<T>) -> Result<(), ClientError> {
        self.write(entry, UpdateType::Delete).await
    }

    /// Reads the entries of one table that match a query.
    ///
    /// Typed by the table, so the reply is decoded into that table's key and
    /// action rather than handed back as protobuf.
    pub async fn read<T: Table>(
        &mut self,
        query: &TableQuery<T>,
    ) -> Result<Vec<TableEntry<T>>, ClientError>
    where
        T::Priority: FromPriority,
    {
        let mut stream = self
            .client
            .read(ReadRequest {
                device_id: self.device_id,
                entities: vec![Entity {
                    entity: Some(EntityKind::TableEntry(query.to_proto())),
                }],
                ..Default::default()
            })
            .await?
            .into_inner();

        let mut out = Vec::new();
        // A Read is a server stream: the target may answer in several
        // responses, and the Scala implementation keeping only `.last` is why
        // it can lose entries on a large table. Every response is drained here.
        while let Some(response) = stream.message().await? {
            for entity in response.entities {
                if let Some(EntityKind::TableEntry(te)) = entity.entity {
                    out.push(TableEntry::<T>::from_proto(&te)?);
                }
            }
        }
        Ok(out)
    }

    /// Installs a forwarding pipeline: the p4info plus the target-specific
    /// binary (for bmv2, the `.json` p4c writes beside the p4info).
    pub async fn set_forwarding_pipeline_config(
        &mut self,
        p4info: P4Info,
        device_config: Vec<u8>,
        action: set_forwarding_pipeline_config_request::Action,
    ) -> Result<(), ClientError> {
        self.client
            .set_forwarding_pipeline_config(p4v1::SetForwardingPipelineConfigRequest {
                device_id: self.device_id,
                election_id: Some(self.election_id),
                action: action as i32,
                config: Some(p4v1::ForwardingPipelineConfig {
                    p4info: Some(p4info),
                    p4_device_config: device_config,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .await?;
        Ok(())
    }

    /// Reads back the pipeline the target is running.
    ///
    /// A target with nothing installed reports that as an error — bmv2 answers
    /// `FAILED_PRECONDITION` — so that arrives as [`ClientError::Rpc`], not as
    /// an empty success.
    pub async fn get_forwarding_pipeline_config(
        &mut self,
    ) -> Result<p4v1::ForwardingPipelineConfig, ClientError> {
        let response = self
            .client
            .get_forwarding_pipeline_config(p4v1::GetForwardingPipelineConfigRequest {
                device_id: self.device_id,
                ..Default::default()
            })
            .await?
            .into_inner();
        response.config.ok_or(ClientError::NoPipelineConfig)
    }
}
