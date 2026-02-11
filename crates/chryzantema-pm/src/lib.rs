use ollama::Ollama;
use chryzantema_sdk::{Petal};
use std::collections::HashMap;

pub struct PetalManager {
    pub petals: HashMap<String, Box<dyn Petal>>,
}

impl PetalManager {
    pub fn new() -> Self {
        let mut petals: HashMap<String, Box<dyn Petal>> = HashMap::new();

        petals.insert(String::from("ollama"), Box::new(Ollama::new()));
         
        Self { petals }
    }
}

