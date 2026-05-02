use serde::{Serialize, Deserialize};
use crate::{LlmEvent, ToolEvent, Types};

pub enum PetalKind {
    Ai, 
    Tool
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum EventKind {
    AiEvent(LlmEvent), 
    ToolEvent(ToolEvent),
}

impl EventKind {
    pub fn get_payload(&self) -> Types {
        match self {
            Self::AiEvent(ai_event) => ai_event.payload.clone(),
            Self::ToolEvent(tool_event) => tool_event.payload.clone(),
        }
    }
    pub fn get_petal_name(&self) -> String {
        match self {
            Self::AiEvent(ai_event) => ai_event.petal_name.clone(),
            Self::ToolEvent(tool_event) => tool_event.petal_name.clone(),
        }
    }
    pub fn change_payload(self, payload: Types) -> Self {
        match self {
            Self::AiEvent(ai_event) => {
                let new_ai_event = LlmEvent {
                    petal_name: ai_event.petal_name,
                    event_name: ai_event.event_name,
                    model_name: ai_event.model_name,
                    payload,                
                };
                Self::AiEvent(new_ai_event)
            },
            Self::ToolEvent(tool_event) => {
                let new_tool_event = ToolEvent {
                    petal_name: tool_event.petal_name,
                    event_name: tool_event.event_name,
                    payload,                
                };
                Self::ToolEvent(new_tool_event)
            },
        }
    }
}
