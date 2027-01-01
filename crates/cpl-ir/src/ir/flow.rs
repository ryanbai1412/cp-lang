/// A loop's two destinations. Breaks reach the following statement, continues
/// reach the step. Lenders introduce neither destination.
#[derive(Default)]
pub struct Exits<S> {
    pub breaks: Option<S>,
    pub conts: Option<S>,
}

impl<S> Exits<S> {
    pub fn record(&mut self, brk: bool, state: S, join: impl FnOnce(S, S) -> S) {
        let out = if brk {
            &mut self.breaks
        } else {
            &mut self.conts
        };
        *out = Some(match out.take() {
            Some(old) => join(old, state),
            None => state,
        });
    }
}
