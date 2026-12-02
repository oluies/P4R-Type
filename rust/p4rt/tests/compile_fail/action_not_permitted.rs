// The table's action enum is exactly its p4info `actionRefs`, so an action
// belonging to another table is not nameable here.
use p4rt::{Bits, Exact, TableEntry};
use p4rt_fixtures::quackmpp::quack_mpp_exchange::{self as exchange, QuackMppExchange};

fn main() {
    let _ = TableEntry::<QuackMppExchange>::new(
        exchange::Key { meta_quack_bucket: Exact(Bits::lit::<7>()) },
        exchange::Action::SomeOtherTablesAction,
    );
}
