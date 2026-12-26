//! The languages there is a dictionary for.

macro_rules! languages {
    ($($language:ident $code:literal $name:literal $accents:literal)*) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum Language {
            /// Shipped with the keyboard. The others are downloaded.
            #[default]
            $($language,)*
        }

        impl Language {
            pub const ALL: [Self; [$($code),*].len()] = [$(Self::$language),*];

            /// Names files and is kept in the settings: never change one.
            pub fn code(self) -> &'static str {
                match self { $(Self::$language => $code,)* }
            }

            pub fn name(self) -> &'static str {
                match self { $(Self::$language => $name,)* }
            }

            /// Letters offered by a long press on the key that types them.
            pub fn accents(self) -> &'static str {
                match self { $(Self::$language => $accents,)* }
            }
        }
    };
}

// French, then in the order of the list in the settings.
languages! {
    French "fr" "Français" "àâæäçéèêëîïñôœöùûüÿ"
    Afrikaans "af" "Afrikaans" "áäéêèëíîïóôöúûüý"
    Indonesian "id" "Bahasa Indonesia" "é"
    Catalan "ca" "Català" "àçéèíïóòúü"
    Cebuano "ceb" "Cebuano" "áàâéèíìñóòúù"
    Czech "cs" "Čeština" "áčďéěíňóřšťúůýž"
    Danish "da" "Dansk" "åæáéøóö"
    German "de" "Deutsch" "äàéöüß"
    SwissGerman "de_CH" "Deutsch (Schweiz)" "äàâçéèêöôü"
    Estonian "et" "Eesti" "äõöšüž"
    English "en" "English" "àâæäçéèêëîïñôœöùûüÿ"
    BritishEnglish "en_GB" "English (UK)" "àâæäçéèêëîïñôœöùûüÿ"
    Spanish "es" "Español" "áéíïñóúü"
    Esperanto "eo" "Esperanto" "ĉĝĥĵŝŭ"
    Basque "eu" "Euskara" "çñü"
    Filipino "tl" "Filipino" "áàâéèíìñóòúù"
    Irish "ga" "Gaeilge" "áéíóú"
    Galician "gl" "Galego" "áéíïñóúü"
    Croatian "hr" "Hrvatski" "čćđšž"
    Icelandic "is" "Íslenska" "áæðéíóöþúý"
    Italian "it" "Italiano" "àáèéìíîòóùú"
    Latvian "lv" "Latviešu" "āčēģīķļņšūž"
    Lithuanian "lt" "Lietuvių" "ąčėęįšųūž"
    Hungarian "hu" "Magyar" "áéíóöőúüű"
    Malagasy "mg" "Malagasy" "àâéèêìñôò"
    Dutch "nl" "Nederlands" "áäàéëèêíïóöôúü"
    Bokmal "nb" "Norsk bokmål" "åæàéèêøòóô"
    Nynorsk "nn" "Norsk nynorsk" "åæàéèêøòóô"
    Polish "pl" "Polski" "ąćęłńóśżź"
    BrazilianPortuguese "pt_BR" "Português (Brasil)" "ãáâàçéêíóõôúü"
    Portuguese "pt_PT" "Português (Portugal)" "ãáâàçéêíóõôúü"
    Romanian "ro" "Română" "ăâîșț"
    Slovak "sk" "Slovenčina" "áäčďéíĺľňóôŕšťúýž"
    Slovenian "sl" "Slovenščina" "čćđšž"
    Serbian "sr" "Srpski (latinica)" "čćđšž"
    Finnish "fi" "Suomi" "äåöšž"
    Swedish "sv" "Svenska" "åäàéèö"
    TokiPona "tok" "Toki Pona" ""
    Turkish "tr" "Türkçe" "âçğıîöşüû"
}

impl Language {
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|language| language.code() == code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::keys_of;

    #[test]
    fn every_language_is_found_again_and_its_accents_have_a_key() {
        for language in Language::ALL {
            assert_eq!(Language::from_code(language.code()), Some(language));
            for accent in language.accents().chars() {
                assert!(!keys_of(accent).is_empty(), "{accent} of {language:?}");
            }
        }
    }
}
