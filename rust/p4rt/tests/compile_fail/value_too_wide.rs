// 600 does not fit `bit<9>`. On the Scala side nothing stops this: typegen
// never reads bitwidth, so an over-large value reaches the switch and
// misroutes silently (ARCHITECTURE.md, "The limits of the encoding").
use p4rt::{Bits, Exact, TableEntry};
use p4rt_fixtures::quackmpp::quack_mpp_exchange::{self as exchange, QuackMppExchange};

fn main() {
    let _ = TableEntry::<QuackMppExchange>::new(
        exchange::Key { meta_quack_bucket: Exact(Bits::lit::<7>()) },
        // port is bit<9>
        exchange::Action::SetWorker { worker_id: Bits::lit::<3>(), port: Bits::lit::<600>() },
    );
}
