// A dataplane author renames `bucket` to `bucket_v2` in the P4. The controller
// must stop compiling. This is the guarantee QuackMPP spec 003 depends on.
use p4rt::{Bits, Exact, TableEntry};
use p4rt_fixtures::quackmpp::quack_mpp_exchange::{self as exchange, QuackMppExchange};

fn main() {
    let _ = TableEntry::<QuackMppExchange>::new(
        exchange::Key { meta_quack_bucket_v2: Exact(Bits::lit::<7>()) },
        exchange::Action::NoAction,
    );
}
