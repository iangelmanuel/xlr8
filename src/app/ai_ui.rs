//! OpenRouter from the app (SPEC 17): the `ai-worker` handle and its
//! answers (key status, model list, Settings' «Test»).

use super::App;
use crate::ai::worker::{AiJob, AiReply, AiWorker};

impl App {
    /// Sends `job` to `ai-worker`, starting it the first time.
    pub(super) fn ai_send(&mut self, job: AiJob) {
        if self.bench.is_some() {
            return;
        }
        let proxy = self.proxy.clone();
        let data_dir = self.data_dir.clone();
        self.ai_worker
            .get_or_insert_with(|| AiWorker::spawn(proxy, data_dir))
            .send(job);
    }

    /// `UserEvent::Ai`: Settings shows what arrived.
    pub(super) fn on_ai_reply(&mut self, reply: AiReply) {
        let Some(state) = &mut self.settings_ui else {
            return;
        };
        match reply {
            AiReply::KeyStatus(status, error) => {
                state.ai.key_status = Some(status);
                state.ai.key_error = error;
            }
            AiReply::Models(result) => {
                state.ai.models = Some(
                    result
                        .map(|(models, _)| std::sync::Arc::new(models))
                        .map_err(|err| err.to_string()),
                );
            }
            AiReply::Test(result) => {
                state.ai.testing = false;
                state.ai.test = Some(result.map_err(|err| err.to_string()));
            }
        }
        self.schedule_redraw();
    }
}
