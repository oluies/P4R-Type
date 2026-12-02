// QuackMPP.exchange is exact-only, so the spec fixes its priority at 0. The
// Scala side leaves `priority: Int` open and lists it as a gap (§7); here
// there is no integer to pass.
use p4rt::{Bits, Exact, Priority, TableEntry};
use p4rt_fixtures::quackmpp::quack_mpp_exchange::{self as exchange, QuackMppExchange};

fn main() {
    let _ = TableEntry::<QuackMppExchange>::with_priority(
        exchange::Key { meta_quack_bucket: Exact(Bits::lit::<7>()) },
        exchange::Action::NoAction,
        Priority(10),
    );
}
