use hegel::TestCase;
use nargs_pbt::driver::Evaluator;
use nargs_pbt::props;

#[hegel::main(test_cases = 200)]
fn main(tc: TestCase) {
    props::completes(tc, Evaluator::Iets);
}
