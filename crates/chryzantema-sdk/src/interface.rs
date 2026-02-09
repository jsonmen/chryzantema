use crate::types::Types;

trait Petal {
    fn handle_event(&mut self, m: Types) -> Types;
}
