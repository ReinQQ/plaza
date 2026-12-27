use super::*;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    #[default]
    Login,
    Register,
    Mail,
    Reset,
    Edit,
    Password,
    Delete,
}

#[derive(Default)]
pub(super) struct Form {
    mode: Mode,
    name: String,
    email: String,
    token: String,
    current: String,
    password: String,
    repeat: String,
    focused: bool,
    pending: Option<u64>,
}

fn reset_token(value: &str) -> Option<&str> {
    let value = value.trim();
    let token = value
        .strip_prefix("https://plaza.one/reset/")
        .unwrap_or(value)
        .split(['?', '#'])
        .next()?;
    (!token.is_empty() && !token.contains(['/', ' ', '\n'])).then_some(token)
}

impl Form {
    fn switch(&mut self, mode: Mode, f: &FrameData<'_>) {
        *self = Self {
            mode,
            ..Self::default()
        };
        if mode == Mode::Edit
            && let Some(user) = &f.view.app.user
        {
            self.name = user.username.clone();
            self.email = user.email.clone();
        }
    }

    pub(super) fn advance(&mut self, f: &FrameData<'_>) {
        if let Some(revision) = self.pending {
            if f.view.completed != revision {
                let next = if self.mode == Mode::Mail {
                    Mode::Reset
                } else {
                    Mode::Login
                };
                self.switch(next, f);
                if f.view.app.is_authenticated() {
                    f.backend.send(Action::Stats);
                }
            } else if matches!(f.view.message, Some((_, true))) {
                self.pending = None;
                self.focused = false;
            }
        }
        let private = matches!(self.mode, Mode::Password | Mode::Edit | Mode::Delete);
        if (private && !f.view.app.is_authenticated())
            || (f.view.app.is_authenticated() && !private && self.mode != Mode::Login)
        {
            self.switch(Mode::Login, f);
        }
    }

    pub(super) fn caption(&self, f: &FrameData<'_>) -> &'static str {
        match self.mode {
            Mode::Login if f.view.app.is_authenticated() => f.tr("Профиль", "Profile"),
            Mode::Login => f.tr("Вход", "Sign in"),
            Mode::Register => f.tr("Регистрация", "Register"),
            Mode::Mail => f.tr("Восстановление пароля", "Reset password"),
            Mode::Reset => f.tr("Новый пароль", "New password"),
            Mode::Edit => f.tr("Изменить профиль", "Edit profile"),
            Mode::Password => f.tr("Смена пароля", "Change password"),
            Mode::Delete => f.tr("Удалить аккаунт", "Delete account"),
        }
    }

    fn submit(&mut self, f: &FrameData<'_>) -> Option<Action> {
        let username = self.name.trim();
        let email = self.email.trim();
        if matches!(self.mode, Mode::Register | Mode::Edit)
            && (!(4..=32).contains(&username.len())
                || !username
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
        {
            f.backend.error(
                "Логин должен содержать 4–32 символа (A–Z, a–z, 0–9, - и _).",
                "Username must be 4–32 characters (A–Z, a–z, 0–9, - or _).",
            );
            return None;
        }
        if matches!(self.mode, Mode::Register | Mode::Edit | Mode::Mail)
            && !email
                .split_once('@')
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
        {
            f.backend.error("Укажите почту.", "Enter an email address.");
            return None;
        }
        if matches!(self.mode, Mode::Register | Mode::Reset | Mode::Password)
            && (self.password.chars().count() < 3 || self.password != self.repeat)
        {
            f.backend.error(
                "Пароли должны совпадать и содержать не менее 3 символов.",
                "Passwords must match and contain at least 3 characters.",
            );
            return None;
        }
        if (self.mode == Mode::Login && (username.is_empty() || self.password.is_empty()))
            || (matches!(self.mode, Mode::Edit | Mode::Password | Mode::Delete)
                && self.current.is_empty())
        {
            f.backend
                .error("Заполните все поля.", "Complete all fields.");
            return None;
        }
        Some(match self.mode {
            Mode::Login => Action::Login(username.into(), self.password.clone()),
            Mode::Register => {
                Action::Register(username.into(), email.into(), self.password.clone())
            }
            Mode::Mail => Action::ResetMail(email.into()),
            Mode::Reset => {
                let Some(token) = reset_token(&self.token) else {
                    f.backend.error(
                        "Вставьте ссылку из письма.",
                        "Paste the link from the email.",
                    );
                    return None;
                };
                Action::ResetPassword(token.into(), self.password.clone())
            }
            Mode::Edit => Action::Profile(username.into(), email.into(), self.current.clone()),
            Mode::Password => Action::Password(self.current.clone(), self.password.clone()),
            Mode::Delete => Action::Delete(self.current.clone()),
        })
    }

    pub(super) fn draw(&mut self, ui: &mut Ui, f: &FrameData<'_>) -> Option<Dialog> {
        let t = f.t;
        let busy = f.view.busy || self.pending.is_some();
        if busy {
            image(
                ui,
                rect(389., 261., 26., 26.),
                f.assets.hourglass.frame(ui.ctx()),
            );
            ui.disable();
        }
        if self.mode == Mode::Login
            && let Some(user) = &f.view.app.user
        {
            image(ui, rect(18., 44., 53., 108.), f.assets.id("register"));
            label(
                ui,
                rect(88., 39., 328., 26.),
                &user.username,
                font(19., true),
                t.text,
            );
            label(
                ui,
                rect(88., 69., 328., 22.),
                &user.email,
                font(14., false),
                t.text,
            );
            label(
                ui,
                rect(88., 96., 328., 21.),
                &format!(
                    "{} {}",
                    f.tr("На Plaza с", "Joined"),
                    crate::backend::date(user.created_at, "%d.%m.%Y")
                ),
                font(13., false),
                t.text,
            );
            if let Some(stats) = &f.view.stats {
                label(
                    ui,
                    rect(88., 125., 328., 22.),
                    &format!(
                        "{} {}   •   {} {}",
                        f.tr("Оценки", "Reactions"),
                        stats.reactions,
                        f.tr("Избранное", "Favorites"),
                        stats.favorites
                    ),
                    font(14., false),
                    t.text,
                );
            }
            if text_button(
                ui,
                rect(17., 164., 398., 29.),
                t,
                f.tr("Избранное", "Favorites"),
                false,
            ) {
                f.backend.send(Action::Tracks(List::Favorites, 1));
                return Some(Dialog::list(List::Favorites));
            }
            for (x, y, mode, name) in [
                (
                    17.,
                    201.,
                    Mode::Edit,
                    f.tr("Изменить профиль", "Edit profile"),
                ),
                (
                    219.,
                    201.,
                    Mode::Password,
                    f.tr("Сменить пароль", "Change password"),
                ),
                (
                    17.,
                    244.,
                    Mode::Delete,
                    f.tr("Удалить аккаунт…", "Delete account…"),
                ),
            ] {
                if text_button(ui, rect(x, y, 196., 28.), t, name, false) {
                    self.switch(mode, f);
                }
            }
            if text_button(
                ui,
                rect(219., 244., 158., 28.),
                t,
                f.tr("Выйти", "Sign out"),
                false,
            ) {
                self.pending = Some(f.view.completed);
                f.backend.send(Action::Logout);
            }
            return None;
        }
        let mode = self.mode;
        let enter =
            mode != Mode::Delete && ui.is_enabled() && ui.input(|i| i.key_pressed(Key::Enter));
        let registering = mode == Mode::Register;
        image(
            ui,
            rect(15., 43., 46., if registering { 94. } else { 48. }),
            f.assets.id(if registering { "register" } else { "key" }),
        );
        let mut y = 43.;
        let mut field = |ui: &mut Ui, name: &str, value: &mut String, password: bool| {
            label(ui, rect(70., y, 130., 26.), name, font(14., false), t.text);
            let widget = input(ui, rect(201., y, 215., 26.), t, value, password);
            if !self.focused && ui.is_enabled() {
                widget.request_focus();
                self.focused = true;
            }
            y += 36.;
        };
        if matches!(mode, Mode::Login | Mode::Register | Mode::Edit) {
            field(ui, f.tr("Логин", "Username"), &mut self.name, false);
        }
        if matches!(mode, Mode::Register | Mode::Edit | Mode::Mail) {
            field(ui, "E-mail", &mut self.email, false);
        }
        if mode == Mode::Reset {
            field(
                ui,
                f.tr("Ссылка или код", "Link or token"),
                &mut self.token,
                true,
            );
        }
        if matches!(mode, Mode::Edit | Mode::Password | Mode::Delete) {
            field(
                ui,
                f.tr("Старый пароль", "Current password"),
                &mut self.current,
                true,
            );
        }
        if matches!(
            mode,
            Mode::Register | Mode::Login | Mode::Password | Mode::Reset
        ) {
            field(ui, f.tr("Пароль", "Password"), &mut self.password, true);
            if mode != Mode::Login {
                field(
                    ui,
                    f.tr("Повторите", "Repeat password"),
                    &mut self.repeat,
                    true,
                );
            }
        }
        if mode == Mode::Delete {
            center(
                ui,
                rect(10., 113., 412., 32.),
                f.tr(
                    "Аккаунт будет удалён навсегда.",
                    "This permanently deletes your account.",
                ),
                font(14., true),
                t.text,
            );
        }
        if mode == Mode::Login {
            if text_button(
                ui,
                rect(71., 144., 165., 28.),
                t,
                f.tr("Регистрация", "Register"),
                false,
            ) {
                self.switch(Mode::Register, f);
                return None;
            }
            if text_button(
                ui,
                rect(242., 144., 174., 28.),
                t,
                f.tr("Забыли пароль?", "Forgot password?"),
                false,
            ) {
                self.switch(Mode::Mail, f);
                return None;
            }
        } else if mode == Mode::Mail
            && text_button(
                ui,
                rect(71., 115., 345., 28.),
                t,
                f.tr("Уже есть ссылка из письма", "I already have a reset link"),
                false,
            )
        {
            self.switch(Mode::Reset, f);
            return None;
        }
        let action = match mode {
            Mode::Login => f.tr("Войти", "Sign in"),
            Mode::Register => f.tr("Создать аккаунт", "Create account"),
            Mode::Mail => f.tr("Отправить письмо", "Send reset link"),
            Mode::Delete => f.tr("Удалить навсегда", "Delete forever"),
            _ => f.tr("Сохранить", "Save"),
        };
        if mode != Mode::Login
            && text_button(
                ui,
                rect(71., 205., 139., 29.),
                t,
                f.tr("Отмена", "Cancel"),
                false,
            )
        {
            self.switch(Mode::Login, f);
            return None;
        }
        if (text_button(ui, rect(230., 205., 186., 29.), t, action, false) || enter)
            && let Some(action) = self.submit(f)
        {
            self.pending = Some(f.view.completed);
            f.backend.send(action);
        }
        if busy {
            label(
                ui,
                rect(70., 260., 306., 24.),
                f.tr("Подождите…", "Please wait…"),
                font(13., false),
                t.text,
            );
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reset_links() {
        assert_eq!(
            super::reset_token(" https://plaza.one/reset/abc?lang=en "),
            Some("abc")
        );
        assert_eq!(super::reset_token("test"), Some("test"));
        assert_eq!(super::reset_token("https://other.invalid/reset/abc"), None);
        assert_eq!(super::reset_token(""), None);
    }
}
