pub mod types;
pub mod interface;

pub use interface::Petal;
pub use types::Types;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_message() {
        println!("{:?}", Types::Message(String::from("Hello")));
    }

}
