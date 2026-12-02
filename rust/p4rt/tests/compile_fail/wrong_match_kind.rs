// meta.quack.bucket is an EXACT field; a ternary value is the wrong shape and
// cannot be substituted.
use p4rt::{Bits, TableEntry, Ternary};
use p4rt_fixtures::quackmpp::quack_mpp_exchange::{self as exchange, QuackMppExchange};

fn main() {
    let _ = TableEntry::<QuackMppExchange>::new(
        exchange::Key {
            meta_quack_bucket: Ternary { value: Bits::lit::<7>(), mask: Bits::lit::<255>() },
        },
        exchange::Action::NoAction,
    );
}
