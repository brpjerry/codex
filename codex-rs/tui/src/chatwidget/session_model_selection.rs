//! Session-only model selections leave durable defaults untouched.

use super::*;
use crate::bottom_pane::SelectionSecondaryAction;
use crate::keymap::ListAction;
use crate::model_catalog::LUNA_RESERVE_MODEL;

pub(super) enum PickerScope {
    Default,
    Session,
    PlanPrompt,
}

impl ChatWidget {
    pub(super) fn provider_requires_session_selection(&self) -> bool {
        !self.model_catalog.is_default_provider()
            || (self.model_catalog.provider().is_none()
                && self.thread_params_mode != crate::ThreadParamsMode::Cloud)
    }

    pub(super) fn picker_scope(
        &self,
        model: &str,
        effort: Option<&ReasoningEffortConfig>,
    ) -> PickerScope {
        if self.provider_requires_session_selection() {
            return PickerScope::Session;
        }
        if self.thread_params_mode != crate::ThreadParamsMode::Cloud
            && effort != Some(&ReasoningEffortConfig::Ultra)
            && self.should_prompt_plan_mode_reasoning_scope(model, effort.cloned())
        {
            return PickerScope::PlanPrompt;
        }
        // Like Desktop, an effort edit on an existing thread leaves the default alone.
        let started =
            self.turn_lifecycle.has_turn_history || self.turn_lifecycle.is_running_or_admitted();
        if started && self.selected_model_and_effort().0 == model {
            PickerScope::Session
        } else {
            PickerScope::Default
        }
    }

    pub(super) fn session_model_shortcut(
        &self,
        model: String,
        effort: Option<ReasoningEffortConfig>,
    ) -> Option<SelectionSecondaryAction> {
        // Reserve selections are already session-only.
        if model == LUNA_RESERVE_MODEL {
            return None;
        }
        let key = key_hint::plain(KeyCode::Char('s'));
        let keymap = self.bottom_pane.list_keymap();
        let scope = self.picker_scope(&model, effort.as_ref());
        let mut hints = Vec::new();
        if let Some(accept) = keymap.primary_hint(ListAction::Accept) {
            let label = match scope {
                PickerScope::Session => " session",
                PickerScope::PlanPrompt => " scope · ",
                PickerScope::Default if effort == Some(ReasoningEffortConfig::Ultra) => " apply · ",
                PickerScope::Default => " default · ",
            };
            hints.extend([accept.into(), label.dim()]);
        }
        if !matches!(scope, PickerScope::Session) || hints.is_empty() {
            hints.extend([key.into(), " session".dim()]);
        }
        if let Some(cancel) = keymap.primary_hint(ListAction::Cancel) {
            hints.extend([" · ".dim(), cancel.into(), " back".dim()]);
        }
        Some(SelectionSecondaryAction {
            key,
            footer_hint: hints.into(),
            action: self.select_session_model_action(model, effort),
        })
    }

    pub(super) fn select_session_model_action(
        &self,
        model: String,
        effort: Option<ReasoningEffortConfig>,
    ) -> SelectionAction {
        let warning = effort
            .as_ref()
            .and_then(|effort| self.ultra_reasoning_concurrency_warning(effort));
        let scoped = self.scope_model_picker_event();
        Box::new(move |tx| {
            tx.send(scoped(AppEvent::SelectSessionModel {
                model: model.clone(),
                effort: effort.clone(),
                service_tier: None,
            }));
            if let Some(warning) = warning.clone() {
                tx.send(scoped(AppEvent::InsertHistoryCell(Box::new(
                    history_cell::new_warning_event(warning),
                ))));
            }
        })
    }
}
