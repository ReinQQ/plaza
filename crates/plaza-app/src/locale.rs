#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub fn from_code(code: &str) -> Self {
        if code.starts_with("ru") {
            Self::Ru
        } else {
            Self::En
        }
    }
    pub fn text<'a>(self, ru: &'a str, en: &'a str) -> &'a str {
        if self == Self::Ru { ru } else { en }
    }
    pub fn code(self) -> &'static str {
        self.text("ru-RU", "en-US")
    }
}
