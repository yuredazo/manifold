use super::{Hub, Input};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Helper {
    AdminInput,
    SecureDesktop,
}

impl Helper {
    fn installed(self) -> bool {
        match self {
            Helper::AdminInput => crate::admin::installed(),
            Helper::SecureDesktop => crate::secure::installed(),
        }
    }

    fn set_installed(self, on: bool) -> bool {
        match self {
            Helper::AdminInput => crate::admin::set_installed(on),
            Helper::SecureDesktop => crate::secure::set_installed(on),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct HelperState {
    pub on: bool,
    pub busy: bool,
    // Some(on) when switching to `on` failed.
    pub failed: Option<bool>,
}

impl HelperState {
    pub fn new(on: bool) -> Self {
        Self { on, ..Self::default() }
    }

    fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        *self = Self { busy: true, failed: None, ..*self };
        true
    }

    fn finish(&mut self, wanted: bool, done: bool, installed: bool) {
        *self = Self { on: installed, busy: false, failed: (!done).then_some(wanted) };
    }
}

impl Hub {
    // The UAC prompt for a helper can stay open for a while, and the network must not wait for it.
    pub(super) fn switch_helper(&mut self, helper: Helper, on: bool) {
        if !self.helper_mut(helper).begin() {
            return;
        }
        let out = self.out.clone();
        std::thread::spawn(move || {
            let done = helper.set_installed(on);
            let _ = out.send(Input::HelperChanged { helper, on, done });
        });
    }

    pub(super) fn helper_changed(&mut self, helper: Helper, on: bool, done: bool) {
        let installed = helper.installed();
        self.helper_mut(helper).finish(on, done, installed);
        if helper == Helper::AdminInput && installed {
            crate::admin::start();
        }
    }

    fn helper_mut(&mut self, helper: Helper) -> &mut HelperState {
        match helper {
            Helper::AdminInput => &mut self.admin_input,
            Helper::SecureDesktop => &mut self.secure_desktop,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::HelperState;

    #[test]
    fn a_second_switch_waits_for_the_first() {
        let mut state = HelperState::new(false);
        assert!(state.begin());
        assert!(!state.begin());
        assert!(state.busy);
    }

    #[test]
    fn a_failed_switch_remembers_what_was_asked_and_shows_what_is_installed() {
        let mut state = HelperState::new(false);
        state.begin();
        state.finish(true, false, false);
        assert_eq!(state, HelperState { on: false, busy: false, failed: Some(true) });
    }

    #[test]
    fn starting_again_clears_the_failure() {
        let mut state = HelperState { on: false, busy: false, failed: Some(true) };
        state.begin();
        assert_eq!(state.failed, None);
        state.finish(true, true, true);
        assert_eq!(state, HelperState::new(true));
    }
}
