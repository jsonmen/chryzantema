pub mod communication;
pub mod traits;
pub mod types;

pub use communication::{Event, receive_event, send_event};
pub use traits::{Petal, PetalCli};
pub use types::Types;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_message() {
        println!("{:?}", Types::Message(String::from("Hello")));
    }
}
