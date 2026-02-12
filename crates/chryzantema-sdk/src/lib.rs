pub mod types;
pub mod traits;
pub mod communication;

pub use traits::Petal;
pub use types::Types;
pub use communication::{Event, send_event, receive_event};


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_message() {
        println!("{:?}", Types::Message(String::from("Hello")));
    }

}
