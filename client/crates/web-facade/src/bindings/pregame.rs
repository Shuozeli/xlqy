//! 注册 and 创建角色 methods of `WebFacade`.

use wasm_bindgen::prelude::wasm_bindgen;

use super::{WebFacade, WebUiEvent};

fn source_value(value: u32) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

#[wasm_bindgen]
impl WebFacade {
    pub fn registration_form(&self, qq: String, repeat: String) -> Result<String, String> {
        self.client.registration_form(qq, repeat)
    }

    pub fn registration_answer(&self, status: u16, body: String) -> Result<(), String> {
        xlqy_app::register_answer(Ok((status, body))).map(|_| ())
    }

    /// 创建角色 from the character list (ignored at four characters).
    pub fn open_character_create(&mut self) {
        self.client.dispatch(WebUiEvent::OpenCharacterCreate);
    }

    /// 门派: 0 释家, 1 儒家, 2 道家 (`CharacterCreateView.professions[].value`).
    pub fn choose_profession(&mut self, value: u32) {
        self.client
            .dispatch(WebUiEvent::ChooseProfession(source_value(value)));
    }

    /// 性别: 0 男, 1 女 (`CharacterCreateView.genders[].value`).
    pub fn choose_gender(&mut self, value: u32) {
        self.client
            .dispatch(WebUiEvent::ChooseGender(source_value(value)));
    }

    pub fn edit_character_name(&mut self, value: String) {
        self.client.dispatch(WebUiEvent::EditCharacterName(value));
    }

    /// 确定: create the character; on success the server enters the world.
    pub fn submit_character_create(&mut self) {
        self.client.dispatch(WebUiEvent::SubmitCharacterCreate);
    }

    /// 取消: back to the character list.
    pub fn back_to_character_select(&mut self) {
        self.client.dispatch(WebUiEvent::BackToCharacterSelect);
    }

    /// 语言 / Language: `zh` or `en` (also `zh-CN`, `en-US`), sent with the
    /// next login, and at once when in game. Returns false and keeps the
    /// current choice otherwise.
    pub fn set_locale(&mut self, code: String) -> bool {
        match xlqy_core::i18n::Locale::from_code(&code) {
            Some(locale) => {
                self.client.set_locale(locale);
                true
            }
            None => false,
        }
    }

    /// The chosen display language code (`zh` or `en`).
    pub fn locale(&self) -> String {
        self.client.locale().code().to_owned()
    }

    /// Page text `source` (its Chinese literal is the key) in the chosen
    /// language; the tables live in this WASM, not in the JS bundle.
    pub fn t(&self, source: String) -> String {
        xlqy_core::i18n::tr_page(self.client.locale(), &source).to_owned()
    }

    /// Page template `source` (a TS template text such as
    /// `本周活跃 ${points}`, the key) with `values` in placeholder order, in
    /// the chosen language. Chinese fills the source template itself.
    pub fn tf(&self, source: String, values: Vec<String>) -> String {
        let values: Vec<&str> = values.iter().map(String::as_str).collect();
        xlqy_core::i18n::tr_template(self.client.locale(), &source, &values)
    }
}
