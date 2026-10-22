//! Reading the selection through UI Automation: no keystrokes, clipboard untouched.
//! Runs only on the UIA worker thread (MTA), see `uia_worker_pool`.

use askanywhere_core::SensitiveText;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationTextPattern, UIA_TextPatternId,
};
use windows::core::Interface;

use crate::target_window::TargetWindow;
use crate::windows::target_window_info::belongs_to_target;

/// Cross-process UIA call limits; a slow app makes the call fail instead of stalling.
const UIA_TIMEOUT_MS: u32 = 200;
/// Upper bound per selection range (UTF-16 units), so a select-all in a huge document
/// cannot flood memory and the popup.
const MAX_CHARS: i32 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiaSelection {
    Selected(SensitiveText),
    Empty,
    PasswordField,
    /// No text pattern, focus outside the target, or a UIA error: try the clipboard.
    NotAvailable,
}

/// UIA client for the calling thread (COM must be initialised as MTA).
pub fn create_client() -> windows::core::Result<IUIAutomation> {
    // SAFETY: COM is initialised on this thread by the caller.
    unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        automation.SetConnectionTimeout(UIA_TIMEOUT_MS)?;
        automation.SetTransactionTimeout(UIA_TIMEOUT_MS)?;
        automation.cast()
    }
}

/// Selection of the focused element, if it belongs to the target process.
pub fn read_selection(automation: &IUIAutomation, target: &TargetWindow) -> UiaSelection {
    read(automation, target).unwrap_or_else(|e| {
        tracing::debug!(error = %e, "UIA selection unavailable");
        UiaSelection::NotAvailable
    })
}

fn read(automation: &IUIAutomation, target: &TargetWindow) -> windows::core::Result<UiaSelection> {
    // SAFETY: COM calls on interfaces created on this thread.
    unsafe {
        let element = automation.GetFocusedElement()?;
        let pid = u32::try_from(element.CurrentProcessId()?).unwrap_or(0);
        if !belongs_to_target(pid, target) {
            return Ok(UiaSelection::NotAvailable);
        }
        if element.CurrentIsPassword()?.as_bool() {
            return Ok(UiaSelection::PasswordField);
        }
        let Ok(pattern) =
            element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        else {
            return Ok(UiaSelection::NotAvailable);
        };
        let ranges = pattern.GetSelection()?;
        let mut text = String::new();
        for index in 0..ranges.Length()? {
            text.push_str(&ranges.GetElement(index)?.GetText(MAX_CHARS)?.to_string());
        }
        Ok(if text.is_empty() {
            UiaSelection::Empty
        } else {
            UiaSelection::Selected(SensitiveText::from(text))
        })
    }
}
