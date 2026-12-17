//! The text shown outside the window: the tray and the notifications. The rest
//! of the interface has its own in `app/src/i18n`.

use orpheus_core::settings::Language;

pub struct Texts {
    pub open: &'static str,
    pub quit: &'static str,
    pub quit_all: &'static str,
    /// Stands for an agent without a bot, at the start of a sentence.
    pub agent: &'static str,
    /// The same, in the list of who is waiting.
    pub agent_in_list: &'static str,
    pub your_turn: &'static str,
    pub needs_you: &'static str,
    pub done: &'static str,
}

pub static EN: Texts = Texts {
    open: "Open Orpheus",
    quit: "Quit",
    quit_all: "Quit and stop agents",
    agent: "Agent",
    agent_in_list: "agent",
    your_turn: "your turn",
    needs_you: "needs you",
    done: "is done",
};

pub static PT: Texts = Texts {
    open: "Abrir o Orpheus",
    quit: "Sair",
    quit_all: "Sair e parar os agentes",
    agent: "Agente",
    agent_in_list: "agente",
    your_turn: "sua vez",
    needs_you: "precisa de você",
    done: "terminou",
};

pub fn texts(language: Language) -> &'static Texts {
    resolve(language, sys_locale::get_locale().as_deref())
}

fn resolve(language: Language, system: Option<&str>) -> &'static Texts {
    match language {
        Language::En => &EN,
        Language::PtBr => &PT,
        Language::Auto if system.is_some_and(|s| s.to_lowercase().starts_with("pt")) => &PT,
        Language::Auto => &EN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_decides_until_a_language_is_chosen() {
        let open = |language, system| resolve(language, system).open;
        assert_eq!(open(Language::Auto, Some("pt-BR")), PT.open);
        assert_eq!(open(Language::Auto, Some("de-DE")), EN.open);
        assert_eq!(open(Language::Auto, None), EN.open);
        assert_eq!(open(Language::En, Some("pt-BR")), EN.open);
        assert_eq!(open(Language::PtBr, Some("en-US")), PT.open);
    }
}
