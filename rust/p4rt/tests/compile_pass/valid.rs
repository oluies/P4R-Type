// The control. Without it every compile-fail test below would pass even if the
// harness rejected everything — the same reason QuackMppTypegenSuite has a
// control proving `compileErrors` reports nothing for a valid snippet.
use p4rt::{Bits, Exact, TableEntry};
use p4rt_fixtures::quackmpp::quack_mpp_exchange::{self as exchange, QuackMppExchange};

fn main() {
    let _ = TableEntry::<QuackMppExchange>::new(
        exchange::Key { meta_quack_bucket: Exact(Bits::lit::<7>()) },
        exchange::Action::SetWorker { worker_id: Bits::lit::<3>(), port: Bits::lit::<1>() },
    );
}
