//! Arayüz dili (i18n).
//!
//! Metinler `assets/i18n/<kod>.toml` dosyalarındadır; her dosya bir dildir.
//! Dosyalar derleme sırasında ikiliye gömülür (`build.rs`), çalışma anında
//! diskten okunmaz. Yeni dil eklemek için klasöre bir dosya koymak yeter;
//! ayrıntılar `assets/i18n/README.md` içinde.
//!
//! Dil kodu `state.toml` `prefs.language` alanında saklanır. Bilinmeyen kodlar
//! Türkçe'ye düşer; bir dil dosyasında eksik olan metin de Türkçe metne düşer.

mod categories;
mod locale;

use locale::{registry, Locale};
use std::fmt;

/// Arayüz dili: yüklü dil dosyalarından birini gösterir.
///
/// Kopyalanabilir küçük bir tanıtıcıdır; metinler dil kaydında tutulur.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Language(u16);

impl Default for Language {
    fn default() -> Self {
        Self::TR
    }
}

impl fmt::Debug for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Language").field(&self.id()).finish()
    }
}

impl Language {
    /// Türkçe: varsayılan ve temel dil (eksik metinler buna düşer).
    pub const TR: Self = Self(0);

    /// Bu dilin kaydı.
    fn locale(self) -> &'static Locale {
        let locales = &registry().locales;
        locales.get(usize::from(self.0)).unwrap_or(&locales[0])
    }

    /// Kalıcı kod (state.toml).
    pub fn id(self) -> &'static str {
        &self.locale().id
    }

    /// Yerel ad (seçicide gösterilir; dile göre değişmez).
    pub fn native_name(self) -> &'static str {
        &self.locale().name
    }

    /// Kayıtlı koddan dil; bilinmeyen → Türkçe.
    ///
    /// Kod ve dosyadaki `aliases` büyük/küçük harf ve baş/son boşluk
    /// gözetmeden eşleştirilir.
    pub fn parse(name: &str) -> Self {
        let name = name.trim().to_lowercase();
        if name.is_empty() {
            return Self::TR;
        }
        registry()
            .locales
            .iter()
            .position(|l| l.matches(&name))
            .and_then(|i| u16::try_from(i).ok())
            .map(Self)
            .unwrap_or(Self::TR)
    }

    /// Sonraki dil (döngüsel).
    pub fn next(self) -> Self {
        let all = Self::all();
        all[(self.index() + 1) % all.len()]
    }

    /// Önceki dil (döngüsel).
    pub fn prev(self) -> Self {
        let all = Self::all();
        all[(self.index() + all.len() - 1) % all.len()]
    }

    /// Listede seçim için sıra numarası.
    pub fn index(self) -> usize {
        Self::all().iter().position(|l| *l == self).unwrap_or(0)
    }

    /// Tüm diller, seçicideki sırayla (seçici panel / test).
    pub fn all() -> &'static [Self] {
        static ALL: std::sync::OnceLock<Vec<Language>> = std::sync::OnceLock::new();
        ALL.get_or_init(|| {
            (0..registry().locales.len())
                .filter_map(|i| u16::try_from(i).ok())
                .map(Self)
                .collect()
        })
    }

    /// Anahtar için yerelleştirilmiş metin.
    ///
    /// Dilde yoksa Türkçe metin, o da yoksa anahtarın adı döner.
    pub fn t(self, key: Msg) -> &'static str {
        self.locale()
            .ui(key)
            .or_else(|| Self::TR.locale().ui(key))
            .unwrap_or(key.key())
    }

    /// Durum satırı hata öneki mi? (tüm diller).
    pub fn is_error_message(message: &str) -> bool {
        Language::all()
            .iter()
            .any(|lang| message.starts_with(lang.t(Msg::ErrorPrefix)))
    }
}

/// Komut Rehberi gezinme modu etiketi (`CommandsBrowseMode`).
pub fn commands_mode_label(
    mode: crate::commands::CommandsBrowseMode,
    lang: Language,
) -> &'static str {
    use crate::commands::CommandsBrowseMode::*;
    match mode {
        Start => lang.t(Msg::CommandsModeStart),
        ByTask => lang.t(Msg::CommandsModeByTask),
        Context => lang.t(Msg::CommandsModeContext),
        AllCommands => lang.t(Msg::CommandsModeAll),
        ServerSecurity => lang.t(Msg::CommandsModeSecurity),
        SystemPath => lang.t(Msg::CommandsModeSystem),
        QuickReference => lang.t(Msg::CommandsModeQuick),
    }
}

/// Arama satırı mod öneki.
pub fn commands_search_prefix(
    mode: crate::commands::CommandsBrowseMode,
    lang: Language,
) -> &'static str {
    use crate::commands::CommandsBrowseMode::*;
    match mode {
        Start => lang.t(Msg::CommandsSearchPrefixStart),
        ByTask => lang.t(Msg::CommandsSearchPrefixTask),
        Context => lang.t(Msg::CommandsSearchPrefixContext),
        AllCommands => lang.t(Msg::CommandsSearchPrefixAll),
        ServerSecurity => lang.t(Msg::CommandsSearchPrefixSecurity),
        SystemPath => lang.t(Msg::CommandsSearchPrefixPath),
        QuickReference => lang.t(Msg::CommandsSearchPrefixQuick),
    }
}

/// Anahtarları ve dosyadaki adlarını (`[ui]` bölümü) birlikte tanımlar.
macro_rules! messages {
    ($($(#[$doc:meta])* $variant:ident => $key:literal,)*) => {
        /// Yerelleştirilebilir arayüz anahtarları.
        ///
        /// Her anahtarın metni dil dosyasının `[ui]` bölümünde, [`Msg::key`]
        /// adıyla durur.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Msg {
            $($(#[$doc])* $variant,)*
        }

        impl Msg {
            /// Tüm anahtarlar, tanım sırasıyla.
            pub const ALL: &'static [Msg] = &[$(Msg::$variant,)*];

            /// Dil dosyasındaki adı (`[ui]` bölümü).
            pub const fn key(self) -> &'static str {
                match self {
                    $(Msg::$variant => $key,)*
                }
            }
        }
    };
}

messages! {
    Settings => "settings",
    Store => "store",
    Categories => "categories",
    StoreCategories => "store_categories",
    Favorites => "favorites",
    Tools => "tools",
    StoreDetail => "store_detail",
    ToolDetail => "tool_detail",
    Keyboard => "keyboard",
    Update => "update",
    UpdateHint => "update_hint",
    UpdateCatalog => "update_catalog",
    UpdateCatalogHint => "update_catalog_hint",
    UpdateCommandsBank => "update_commands_bank",
    UpdateCommandsBankHint => "update_commands_bank_hint",
    AddCustomTool => "add_custom_tool",
    AddCustomToolHint => "add_custom_tool_hint",
    Theme => "theme",
    ThemeHintOpen => "theme_hint_open",
    ThemeHintClosed => "theme_hint_closed",
    ThemePickTitle => "theme_pick_title",
    Language => "language",
    LanguageHintOpen => "language_hint_open",
    LanguageHintClosed => "language_hint_closed",
    LanguagePickTitle => "language_pick_title",
    SearchHintTight => "search_hint_tight",
    SearchHintWide => "search_hint_wide",
    HelpNavigate => "help_navigate",
    HelpPanel => "help_panel",
    HelpSwitchPanel => "help_switch_panel",
    HelpSearch => "help_search",
    HelpLaunch => "help_launch",
    HelpLaunchInfo => "help_launch_info",
    HelpCloseSearch => "help_close_search",
    HelpClose => "help_close",
    HelpHelp => "help_help",
    HelpFavorite => "help_favorite",
    HelpFavOnly => "help_fav_only",
    HelpNewTool => "help_new_tool",
    HelpDeleteTool => "help_delete_tool",
    HelpRecents => "help_recents",
    HelpProjects => "help_projects",
    HelpProject => "help_project",
    HelpSettings => "help_settings",
    HelpStoreTab => "help_store_tab",
    HelpUpdateCheck => "help_update_check",
    HelpFilePicker => "help_file_picker",
    HelpDefaultAi => "help_default_ai",
    HelpQuit => "help_quit",
    HelpStoreNav => "help_store_nav",
    HelpStoreUpdate => "help_store_update",
    WorkingDir => "working_dir",
    ActiveProject => "active_project",
    DefaultLabel => "default_label",
    SettingsSaved => "settings_saved",
    SettingsUnchanged => "settings_unchanged",
    ThemeSaved => "theme_saved",
    ThemeClosed => "theme_closed",
    ThemePickHint => "theme_pick_hint",
    LanguageSaved => "language_saved",
    LanguageClosed => "language_closed",
    LanguagePickHint => "language_pick_hint",
    ThemeDefault => "theme_default",
    ThemeLight => "theme_light",
    ThemeForest => "theme_forest",
    ThemeAmber => "theme_amber",
    ThemeOcean => "theme_ocean",
    ThemeMidnight => "theme_midnight",
    ThemeRose => "theme_rose",
    ThemeSlate => "theme_slate",
    ThemeCrimson => "theme_crimson",
    AdvTerminal => "adv_terminal",
    AdvWorkdir => "adv_workdir",
    AdvTheme => "adv_theme",
    AdvAi => "adv_ai",
    AdvImage => "adv_image",
    AdvVideo => "adv_video",
    AdvLanguage => "adv_language",
    AdvEmptyHome => "adv_empty_home",
    AdvEmptyDefault => "adv_empty_default",
    AdvEmptyNone => "adv_empty_none",
    AdvKonsoleHint => "adv_konsole_hint",
    AdvCatalog => "adv_catalog",
    AdvUserSettings => "adv_user_settings",
    AdvKeys => "adv_keys",
    AdvErrorPrefix => "adv_error_prefix",
    ErrorPrefix => "error_prefix",
    NoStoreApp => "no_store_app",
    EmptyStoreCategory => "empty_store_category",
    CommandsGuide => "commands_guide",
    CommandsBank => "commands_bank",
    CommandsLocal => "commands_local",
    CommandsCategories => "commands_categories",
    CommandsList => "commands_list",
    CommandsDetail => "commands_detail",
    HelpCommandsTab => "help_commands_tab",
    EmptyCommandsCategory => "empty_commands_category",
    NoCommandSelected => "no_command_selected",
    CommandsSourceTitle => "commands_source_title",
    CommandsBankKind => "commands_bank_kind",
    CommandsLocalKind => "commands_local_kind",
    CommandsLocalList => "commands_local_list",
    CommandsSearchHintTight => "commands_search_hint_tight",
    CommandsSearchHintWide => "commands_search_hint_wide",
    EmptyCommandsSearch => "empty_commands_search",
    EmptyCommandsFavorites => "empty_commands_favorites",
    EmptyLocalCommands => "empty_local_commands",
    CommandsRisk => "commands_risk",
    CommandsPackages => "commands_packages",
    CommandsExamples => "commands_examples",
    HelpUpdates => "help_updates",
    /// Komut paleti başlığı (`:` / `Ctrl+P`).
    PaletteTitle => "palette_title",
    /// Komut paleti tuş ipucu.
    PaletteHint => "palette_hint",
    /// Komut paletinde sonuç yok.
    PaletteEmpty => "palette_empty",
    CommandsInMyToolsHint => "commands_in_my_tools_hint",
    CommandsInMyTools => "commands_in_my_tools",
    ToolCommandCardHint => "tool_command_card_hint",
    ToolCommandCard => "tool_command_card",
    OnboardingKeys => "onboarding_keys",
    OnboardingDailyHint => "onboarding_daily_hint",
    OnboardingDaily => "onboarding_daily",
    OnboardingSomeHint => "onboarding_some_hint",
    OnboardingSome => "onboarding_some",
    OnboardingNewHint => "onboarding_new_hint",
    OnboardingNew => "onboarding_new",
    OnboardingQuestion => "onboarding_question",
    OnboardingTitle => "onboarding_title",
    CommandsCardLessHint => "commands_card_less_hint",
    CommandsCardMoreHint => "commands_card_more_hint",
    CommandsTopOptions => "commands_top_options",
    CommandsInstallWith => "commands_install_with",
    CommandsNotInstalledHere => "commands_not_installed_here",
    CommandsInstalledHere => "commands_installed_here",
    CommandsExampleOutput => "commands_example_output",
    CommandsRelated => "commands_related",
    CommandsConcepts => "commands_concepts",
    CommandsElevated => "commands_elevated",
    CommandsInstallNotes => "commands_install_notes",
    CommandsDraftWarn => "commands_draft_warn",
    CommandsBankFooter => "commands_bank_footer",
    CommandsLocalFooter => "commands_local_footer",
    CommandsLocalNoVerify => "commands_local_no_verify",
    CommandsLocalNoBank => "commands_local_no_bank",
    CommandsModeStart => "commands_mode_start",
    CommandsModeByTask => "commands_mode_by_task",
    CommandsModeContext => "commands_mode_context",
    CommandsModeAll => "commands_mode_all",
    CommandsModeSystem => "commands_mode_system",
    CommandsModeSecurity => "commands_mode_security",
    CommandsModeQuick => "commands_mode_quick",
    CommandsOptions => "commands_options",
    CommandsTip => "commands_tip",
    CommandsQuickColCommand => "commands_quick_col_command",
    CommandsQuickColWhat => "commands_quick_col_what",
    CommandsQuickColExample => "commands_quick_col_example",
    CommandsQuickColLevel => "commands_quick_col_level",
    CommandsQuickColRisk => "commands_quick_col_risk",
    CommandsQuickFilterSection => "commands_quick_filter_section",
    CommandsQuickFilterLevel => "commands_quick_filter_level",
    CommandsQuickFilterRisk => "commands_quick_filter_risk",
    CommandsQuickFilterQuery => "commands_quick_filter_query",
    CommandsQuickCount => "commands_quick_count",
    CommandsQuickHint => "commands_quick_hint",
    CommandsQuickCountShort => "commands_quick_count_short",
    CommandsQuickFilterAll => "commands_quick_filter_all",
    CommandsQuickFilterEmpty => "commands_quick_filter_empty",
    CommandsQuickCardOpen => "commands_quick_card_open",
    CommandsQuickCardClose => "commands_quick_card_close",
    CommandsSearchPrefixQuick => "commands_search_prefix_quick",
    CommandsSearchPrefixSecurity => "commands_search_prefix_security",
    CommandsChecklistList => "commands_checklist_list",
    CommandsFlags => "commands_flags",
    CommandsSyntax => "commands_syntax",
    CommandsPlatforms => "commands_platforms",
    CommandsShells => "commands_shells",
    CommandsAliases => "commands_aliases",
    CommandsSources => "commands_sources",
    CommandsReviewDate => "commands_review_date",
    CommandsSideEffects => "commands_side_effects",
    CommandsMistakes => "commands_mistakes",
    CommandsWhenUseful => "commands_when_useful",
    CommandsFilterNoMatch => "commands_filter_no_match",
    CommandsNoPackageForDistro => "commands_no_package_for_distro",
    CommandsTopicLearning => "commands_topic_learning",
    CommandsTopicRelatedCmds => "commands_topic_related_cmds",
    CommandsTopicRelatedTasks => "commands_topic_related_tasks",
    CommandsNoTopicSelected => "commands_no_topic_selected",
    CommandsTopicsList => "commands_topics_list",
    CommandsTopicGuide => "commands_topic_guide",
    CommandsTopicIntro => "commands_topic_intro",
    CommandsTopicOrder => "commands_topic_order",
    CommandsTopicSubtopics => "commands_topic_subtopics",
    CommandsTopicCmdTable => "commands_topic_cmd_table",
    CommandsTopicTips => "commands_topic_tips",
    CommandsTopicWarnings => "commands_topic_warnings",
    CommandsTopicExercises => "commands_topic_exercises",
    CommandsTopicNext => "commands_topic_next",
    CommandsBeginnerExample => "commands_beginner_example",
    CommandsHostFilterDefault => "commands_host_filter_default",
    CommandsVerification => "commands_verification",
    CommandsOsFitNative => "commands_os_fit_native",
    CommandsOsFitGeneral => "commands_os_fit_general",
    CommandsOsFitOther => "commands_os_fit_other",
    CommandsOsFitNone => "commands_os_fit_none",
    CommandsFilterHint => "commands_filter_hint",
    CommandsFilterCleared => "commands_filter_cleared",
    CommandsChecklistHint => "commands_checklist_hint",
    CommandsChecklistNeverScan => "commands_checklist_never_scan",
    CommandsChecklistStatus => "commands_checklist_status",
    CommandsChecklistNoExample => "commands_checklist_no_example",
    CommandsChecklistTargetTitle => "commands_checklist_target_title",
    CommandsChecklistTargetHint => "commands_checklist_target_hint",
    CommandsChecklistTargetAddTitle => "commands_checklist_target_add_title",
    CommandsChecklistTargetAddHint => "commands_checklist_target_add_hint",
    CommandsChecklistTargetThisDevice => "commands_checklist_target_this_device",
    CommandsChecklistTargetActive => "commands_checklist_target_active",
    CommandsChecklistTargetEmpty => "commands_checklist_target_empty",
    CommandsChecklistTargetKeepDefault => "commands_checklist_target_keep_default",
    CommandsChecklistTargetPrivacy => "commands_checklist_target_privacy",
    CommandsChecklistTargetNameField => "commands_checklist_target_name_field",
    CommandsPathPresenceNote => "commands_path_presence_note",
    CommandsExamplesEasyAdv => "commands_examples_easy_adv",
    CommandsRollback => "commands_rollback",
    CommandsDiagnosis => "commands_diagnosis",
    CommandsSearchPrefixStart => "commands_search_prefix_start",
    CommandsSearchPrefixTask => "commands_search_prefix_task",
    CommandsSearchPrefixContext => "commands_search_prefix_context",
    CommandsSearchPrefixAll => "commands_search_prefix_all",
    CommandsSearchPrefixPath => "commands_search_prefix_path",
    CommandsTaskGroups => "commands_task_groups",
    CommandsProfiles => "commands_profiles",
    CommandsLearningList => "commands_learning_list",
    CommandsContextList => "commands_context_list",
    CommandsRelatedList => "commands_related_list",
    CommandsTasksList => "commands_tasks_list",
    CommandsEmptyTaskGroup => "commands_empty_task_group",
    CommandsEmptySelectProfile => "commands_empty_select_profile",
    CommandsEmptyTaskCommands => "commands_empty_task_commands",
    CommandsPurpose => "commands_purpose",
    CommandsSafeExample => "commands_safe_example",
    CommandsExpectedEffect => "commands_expected_effect",
    CommandsNoTaskSelected => "commands_no_task_selected",
    CommandsDraftGuideWarn => "commands_draft_guide_warn",
    CommandsTaskEnterHint => "commands_task_enter_hint",
    CommandsRiskWhySafe => "commands_risk_why_safe",
    CommandsRiskWhyCaution => "commands_risk_why_caution",
    CommandsRiskWhyDangerous => "commands_risk_why_dangerous",
    CommandsRiskWhyDestructive => "commands_risk_why_destructive",
    CommandsRiskWhyLabel => "commands_risk_why_label",
    CommandsSudoNotNeeded => "commands_sudo_not_needed",
    CommandsNeverAutorun => "commands_never_autorun",
    CommandsLocalPurpose => "commands_local_purpose",
    CommandsLocalBankMatch => "commands_local_bank_match",
    CommandsLocalNoCatalog => "commands_local_no_catalog",
    CommandsPathNeCatalog => "commands_path_ne_catalog",
    CommandsOnlyPathMark => "commands_only_path_mark",
    CommandsCatalogMaybeMark => "commands_catalog_maybe_mark",
    CommandsHelpIa => "commands_help_ia",
    CommandsHelpSpaceProfile => "commands_help_space_profile",
    CommandsHelpEnterInfo => "commands_help_enter_info",
    CommandsHelpEnterCard => "commands_help_enter_card",
    CommandsHelpEscBack => "commands_help_esc_back",
    CommandsStatusOpened => "commands_status_opened",
    CommandsStatusTaskBack => "commands_status_task_back",
    CommandsStatusNavBack => "commands_status_nav_back",
    CommandsStatusTaskDrill => "commands_status_task_drill",
    CommandsBreadcrumbSep => "commands_breadcrumb_sep",
    HelpCommandFavorite => "help_command_favorite",
    HelpCommandFavOnly => "help_command_fav_only",
    /// AI araç aksiyon paneli başlığı.
    Actions => "actions",
    /// Detay satırı / form alanı: "Kategori".
    CategoryLabel => "category_label",
    /// Mağaza manuel kurulum seçenekleri modal başlığı.
    StoreManualMenuTitle => "store_manual_menu_title",
    /// Manuel modalda kaynak URL satırı.
    StoreManualOpenSource => "store_manual_open_source",
    /// Nova’nın kurmadığını belirten kısa uyarı.
    StoreManualNovaDoesNotInstall => "store_manual_nova_does_not_install",
    /// Manuel menü alt bilgi (↑↓ / Enter / Esc).
    StoreManualFooter => "store_manual_footer",
    /// Seçenek yokken yer tutucu.
    StoreManualEmpty => "store_manual_empty",
    /// Modal açılınca durum satırı (kısa; not duvarı değil).
    StoreManualStatusHint => "store_manual_status_hint",
    /// Tek komut gösterim modalı başlığı.
    StoreManualCommandTitle => "store_manual_command_title",
    /// Komut satırı etiketi.
    StoreManualCommandLabel => "store_manual_command_label",
    /// Komut modalı: kaynak açılabilir.
    StoreManualCommandFooterOpen => "store_manual_command_footer_open",
    /// Komut modalı: yalnızca kapat.
    StoreManualCommandFooterClose => "store_manual_command_footer_close",
    EmptyToolsFavorites => "empty_tools_favorites",
    EmptyToolsSearch => "empty_tools_search",
    EmptyToolsCategory => "empty_tools_category",
    NoToolSelected => "no_tool_selected",
    LabelVersion => "label_version",
    LabelTrust => "label_trust",
    LabelSignature => "label_signature",
    LabelInstall => "label_install",
    LabelSource => "label_source",
    LabelNotes => "label_notes",
    LabelUsageExamples => "label_usage_examples",
    LabelLicense => "label_license",
    LabelArchitecture => "label_architecture",
    LabelPlatform => "label_platform",
    LabelCommand => "label_command",
    LabelLink => "label_link",
    Unspecified => "unspecified",
    StatusInstalled => "status_installed",
    StatusInstallable => "status_installable",
    CatalogMethodPrefix => "catalog_method_prefix",
    ArchUnsupported => "arch_unsupported",
    LinkOpenHint => "link_open_hint",
    LinkOpenHintXdg => "link_open_hint_xdg",
    StoreInstallFooterHint => "store_install_footer_hint",
    HideCommandDrafts => "hide_command_drafts",
    HideCommandDraftsHintOn => "hide_command_drafts_hint_on",
    HideCommandDraftsHintOff => "hide_command_drafts_hint_off",
    HideCommandDraftsToggled => "hide_command_drafts_toggled",
    BadgeVerified => "badge_verified",
    BadgeReviewed => "badge_reviewed",
    BadgeDraft => "badge_draft",
    FooterFocusWide => "footer_focus_wide",
    HintFooterTools => "hint_footer_tools",
    HintFooterToolsAi => "hint_footer_tools_ai",
    HintFooterToolsNarrow => "hint_footer_tools_narrow",
    HintFooterCategory => "hint_footer_category",
    HintFooterSettings => "hint_footer_settings",
    HintFooterStoreTab => "hint_footer_store_tab",
    HintFooterStoreCat => "hint_footer_store_cat",
    HintFooterStoreApp => "hint_footer_store_app",
    HintFooterCommands => "hint_footer_commands",
    HintFooterSearch => "hint_footer_search",
    HintFooterSearchTight => "hint_footer_search_tight",
    ModalNoNovaBinary => "modal_no_nova_binary",
    ModalNoLaunchAttempts => "modal_no_launch_attempts",
    PageKeySelect => "page_key_select",
    PageKeyOpen => "page_key_open",
    PageKeyInfo => "page_key_info",
    PageKeyOnward => "page_key_onward",
    PageKeyBack => "page_key_back",
    PageKeyClear => "page_key_clear",
    PageKeyQuit => "page_key_quit",
    PageKeyGo => "page_key_go",
    PageTypeHint => "page_type_hint",
    PageTypeHintShort => "page_type_hint_short",
    PageResults => "page_results",
    PageViewing => "page_viewing",
    PageReadingCpu => "page_reading_cpu",
    PageReadingMemory => "page_reading_memory",
    PageReadingDisk => "page_reading_disk",
    PageMoreText => "page_more_text",
    PageServer => "page_server",
    HomeTitle => "home_title",
    HomeSettings => "home_settings",
    HomeApps => "home_apps",
    HomeAppsNote => "home_apps_note",
    HomeAppsDetail => "home_apps_detail",
    HomeStore => "home_store",
    HomeStoreNote => "home_store_note",
    HomeStoreDetail => "home_store_detail",
    HomeCommands => "home_commands",
    HomeCommandsNote => "home_commands_note",
    HomeCommandsDetail => "home_commands_detail",
    HomeMachine => "home_machine",
    HomeMachineShort => "home_machine_short",
    HelpPath => "help_path",
    HelpTitle => "help_title",
    HelpArrows => "help_arrows",
    HelpEnter => "help_enter",
    HelpEsc => "help_esc",
    HelpType => "help_type",
    HelpTypeWhat => "help_type_what",
    HelpMore => "help_more",
    HelpHome => "help_home",
    PageDesktop => "page_desktop",
    PageQuitHint => "page_quit_hint",
    PageBackHere => "page_back_here",
    PageNoMatch => "page_no_match",
    PageCopied => "page_copied",
    PageCopiedMore => "page_copied_more",
    PageCopySent => "page_copy_sent",
    AppsPath => "apps_path",
    AppsTitle => "apps_title",
    AppsHere => "apps_here",
    AppsElsewhere => "apps_elsewhere",
    AppsNone => "apps_none",
    AppsOften => "apps_often",
    AppsOthers => "apps_others",
    AppsCare => "apps_care",
    AppsUpdateAll => "apps_update_all",
    AppsUpdates => "apps_updates",
    AppsNoUpdates => "apps_no_updates",
    AppsUpdatesLook => "apps_updates_look",
    AppsUpdatesLooking => "apps_updates_looking",
    AppsUpdateDetail => "apps_update_detail",
    AppsGetMore => "apps_get_more",
    AppsCount => "apps_count",
    AppOpen => "app_open",
    AppOpenHere => "app_open_here",
    AppOpenElsewhere => "app_open_elsewhere",
    AppResume => "app_resume",
    AppLogout => "app_logout",
    AppHelp => "app_help",
    AppGuide => "app_guide",
    AppGuideNote => "app_guide_note",
    AppUpdate => "app_update",
    AppUpdateNote => "app_update_note",
    AppUninstall => "app_uninstall",
    AppUninstallNote => "app_uninstall_note",
    AppPin => "app_pin",
    AppUnpin => "app_unpin",
    AppHold => "app_hold",
    AppHoldNote => "app_hold_note",
    AppFree => "app_free",
    AppFreeNote => "app_free_note",
    PageKeyChange => "page_key_change",
    FactNow => "fact_now",
    FactInstalled => "fact_installed",
    FactCommand => "fact_command",
    FactSite => "fact_site",
    HereEnded => "here_ended",
    HereContinue => "here_continue",
    HereFailed => "here_failed",
    HereElsewhere => "here_elsewhere",
    WorkInstalling => "work_installing",
    WorkUpdating => "work_updating",
    WorkRemoving => "work_removing",
    WorkInstalled => "work_installed",
    WorkUpdated => "work_updated",
    WorkRemoved => "work_removed",
    WorkNotInstalled => "work_not_installed",
    WorkNotUpdated => "work_not_updated",
    WorkNotRemoved => "work_not_removed",
    WorkHolding => "work_holding",
    WorkFreeing => "work_freeing",
    WorkHeld => "work_held",
    WorkFreed => "work_freed",
    WorkNotHeld => "work_not_held",
    WorkNotFreed => "work_not_freed",
    WorkSetDone => "work_set_done",
    WorkSetNext => "work_set_next",
    WorkSetFailed => "work_set_failed",
    WorkUnpacking => "work_unpacking",
    WorkTime => "work_time",
    TimeSeconds => "time_seconds",
    TimeMinutes => "time_minutes",
    WorkBackground => "work_background",
    WorkBackgroundNote => "work_background_note",
    WorkLook => "work_look",
    WorkStop => "work_stop",
    WorkStopNote => "work_stop_note",
    WorkStopLater => "work_stop_later",
    WorkStopping => "work_stopping",
    WorkLeaving => "work_leaving",
    WorkQuit => "work_quit",
    WorkWait => "work_wait",
    WorkRetry => "work_retry",
    WorkToList => "work_to_list",
    WorkCancel => "work_cancel",
    WorkSeeResult => "work_see_result",
    WorkNothing => "work_nothing",
    WorkNeedsRoot => "work_needs_root",
    WorkPassword => "work_password",
    WorkPasswordNote => "work_password_note",
    WorkNoPassword => "work_no_password",
    WhyBusy => "why_busy",
    WhyDenied => "why_denied",
    WhyDiskFull => "why_disk_full",
    WhyNoMemory => "why_no_memory",
    WhyNoNetwork => "why_no_network",
    WhyNoPackage => "why_no_package",
    WhyNoProgram => "why_no_program",
    WhyOldCompiler => "why_old_compiler",
    WhyOldLists => "why_old_lists",
    WhyStopped => "why_stopped",
    WhyUnknown => "why_unknown",
    ConfirmInstall => "confirm_install",
    ConfirmUpdate => "confirm_update",
    ConfirmRemove => "confirm_remove",
    ConfirmByNova => "confirm_by_nova",
    ConfirmDiscard => "confirm_discard",
    ConfirmAlso => "confirm_also",
    ConfirmHold => "confirm_hold",
    ConfirmHoldText => "confirm_hold_text",
    ConfirmHoldSelf => "confirm_hold_self",
    ConfirmFree => "confirm_free",
    FactNotInstalled => "fact_not_installed",
    FactFrom => "fact_from",
    FactCommon => "fact_common",
    FactPlace => "fact_place",
    AppInstall => "app_install",
    AppCopyCommand => "app_copy_command",
    AppCopyCommands => "app_copy_commands",
    AppCopyNote => "app_copy_note",
    AppCopySite => "app_copy_site",
    AppByHand => "app_by_hand",
    FromSystem => "from_system",
    FromOpen => "from_open",
    FromNova => "from_nova",
    FromSite => "from_site",
    CommonInstalls => "common_installs",
    CommonStars => "common_stars",
    CountThousand => "count_thousand",
    CountMillion => "count_million",
    StoreAsksPassword => "store_asks_password",
    StoreNoPassword => "store_no_password",
    PageKeyInstall => "page_key_install",
    PageKeyUpdate => "page_key_update",
    PageKeyRemove => "page_key_remove",
    PageKeyPut => "page_key_put",
    PageKeyCopy => "page_key_copy",
    PageKeyStop => "page_key_stop",
    StorePath => "store_path",
    StoreTitle => "store_title",
    StoreSub => "store_sub",
    StoreHighlights => "store_highlights",
    StoreForServer => "store_for_server",
    StoreSuggested => "store_suggested",
    StoreSuggestedSub => "store_suggested_sub",
    StoreAllInstalled => "store_all_installed",
    StoreTop => "store_top",
    StoreTopSub => "store_top_sub",
    StoreSets => "store_sets",
    StoreSetsNote => "store_sets_note",
    StoreSetsSub => "store_sets_sub",
    StoreByKind => "store_by_kind",
    StoreKindTop => "store_kind_top",
    StoreKindSub => "store_kind_sub",
    StoreByNova => "store_by_nova",
    StoreByHand => "store_by_hand",
    StoreAur => "store_aur",
    StoreCompiles => "store_compiles",
    StoreNeedsBrew => "store_needs_brew",
    StoreSetInstall => "store_set_install",
    StoreSetInstallNote => "store_set_install_note",
    StoreSetItems => "store_set_items",
    StorePathSuggested => "store_path_suggested",
    StorePathTop => "store_path_top",
    StorePathSets => "store_path_sets",
    AppSimilar => "app_similar",
    SimilarTitle => "similar_title",
    SimilarSub => "similar_sub",
    UpdatesTitle => "updates_title",
    UpdatesPath => "updates_path",
    UpdatesNone => "updates_none",
    UpdatesMaybe => "updates_maybe",
    UpdatesLooking => "updates_looking",
    UpdatesKnown => "updates_known",
    UpdatesUnknown => "updates_unknown",
    UpdatesLook => "updates_look",
    UpdatesFailed => "updates_failed",
    StoreManual => "store_manual",
    StorePathSimilar => "store_path_similar",
    UpdatesNoneKnown => "updates_none_known",
    UpdatesLookNote => "updates_look_note",
    WorkPasswordAgain => "work_password_again",
    WhyCertificate => "why_certificate",
    CmdPath => "cmd_path",
    CmdPathLessons => "cmd_path_lessons",
    CmdPathPractice => "cmd_path_practice",
    CmdPathTopics => "cmd_path_topics",
    CmdPathJobs => "cmd_path_jobs",
    CmdPathAll => "cmd_path_all",
    CmdPathLists => "cmd_path_lists",
    CmdPathSheet => "cmd_path_sheet",
    CmdLearn => "cmd_learn",
    CmdRemember => "cmd_remember",
    CmdLessons => "cmd_lessons",
    CmdLessonsNote => "cmd_lessons_note",
    CmdLessonsDetail => "cmd_lessons_detail",
    CmdPractice => "cmd_practice",
    CmdPracticeNote => "cmd_practice_note",
    CmdPracticeDetail => "cmd_practice_detail",
    CmdPracticeText => "cmd_practice_text",
    CmdTopics => "cmd_topics",
    CmdTopicsNote => "cmd_topics_note",
    CmdTopicsDetail => "cmd_topics_detail",
    CmdTopicsText => "cmd_topics_text",
    CmdJobs => "cmd_jobs",
    CmdJobsNote => "cmd_jobs_note",
    CmdJobsDetail => "cmd_jobs_detail",
    CmdJobsTitle => "cmd_jobs_title",
    CmdJobsText => "cmd_jobs_text",
    CmdJobCommandsPut => "cmd_job_commands_put",
    CmdJobCommands => "cmd_job_commands",
    CmdJobMore => "cmd_job_more",
    CmdAll => "cmd_all",
    CmdAllNote => "cmd_all_note",
    CmdAllDetail => "cmd_all_detail",
    CmdAllText => "cmd_all_text",
    CmdAllTextOther => "cmd_all_text_other",
    CmdNamesMore => "cmd_names_more",
    CmdKindText => "cmd_kind_text",
    CmdElsewhere => "cmd_elsewhere",
    CmdOther => "cmd_other",
    CmdOtherDetail => "cmd_other_detail",
    CmdLists => "cmd_lists",
    CmdListsNote => "cmd_lists_note",
    CmdListsDetail => "cmd_lists_detail",
    CmdListsText => "cmd_lists_text",
    CmdSheet => "cmd_sheet",
    CmdSheetNote => "cmd_sheet_note",
    CmdSheetDetail => "cmd_sheet_detail",
    CmdSheetEmpty => "cmd_sheet_empty",
    CmdSheetAdd => "cmd_sheet_add",
    CmdSheetAddNote => "cmd_sheet_add_note",
    CmdSheetAddDetail => "cmd_sheet_add_detail",
    CmdSheetRemove => "cmd_sheet_remove",
    CmdSheetAdded => "cmd_sheet_added",
    CmdSheetRemoved => "cmd_sheet_removed",
    CmdSheetPdf => "cmd_sheet_pdf",
    CmdSheetPdfNote => "cmd_sheet_pdf_note",
    CmdSheetText => "cmd_sheet_text",
    CmdSheetTextNote => "cmd_sheet_text_note",
    CmdSheetSaved => "cmd_sheet_saved",
    CmdSheetFailed => "cmd_sheet_failed",
    CmdNextLesson => "cmd_next_lesson",
    CmdLessonMore => "cmd_lesson_more",
    CmdTopicLesson => "cmd_topic_lesson",
    CmdTopicMore => "cmd_topic_more",
    CmdTopicCommands => "cmd_topic_commands",
    CmdKeepInMind => "cmd_keep_in_mind",
    CmdExamplesPut => "cmd_examples_put",
    CmdExamples => "cmd_examples",
    CmdMore => "cmd_more",
    CmdOutput => "cmd_output",
    CmdPracticeHere => "cmd_practice_here",
    CmdSimilar => "cmd_similar",
    CmdEffect => "cmd_effect",
    CmdEffectSafe => "cmd_effect_safe",
    CmdEffectCaution => "cmd_effect_caution",
    CmdEffectDangerous => "cmd_effect_dangerous",
    CmdEffectDestructive => "cmd_effect_destructive",
    CmdDetail => "cmd_detail",
    CmdDetailNote => "cmd_detail_note",
    CmdSyntax => "cmd_syntax",
    CmdWhen => "cmd_when",
    CmdOptions => "cmd_options",
    CmdMistakes => "cmd_mistakes",
    CmdBackToExamples => "cmd_back_to_examples",
    CmdInstallCopy => "cmd_install_copy",
    CmdMissing => "cmd_missing",
    CmdPracticeFailed => "cmd_practice_failed",
    PageKeyTry => "page_key_try",
    PageKeyRead => "page_key_read",
    PageKeySave => "page_key_save",
    CmdLessonsTitle => "cmd_lessons_title",
    CmdLessonsText => "cmd_lessons_text",
    CmdSheetInside => "cmd_sheet_inside",
    CmdNotHere => "cmd_not_here",
    PageKeyApply => "page_key_apply",
    SettingsPath => "settings_path",
    SettingsNova => "settings_nova",
    SystemPath => "system_path",
    SystemTitle => "system_title",
    SystemNow => "system_now",
    SystemWhy => "system_why",
    SystemText => "system_text",
    SystemMine => "system_mine",
    SystemServer => "system_server",
    SystemDesktop => "system_desktop",
    SystemRoleWhy => "system_role_why",
    SystemRoleSaved => "system_role_saved",
    SystemOthers => "system_others",
    SystemLook => "system_look",
    SystemLookWhy => "system_look_why",
    SystemLooking => "system_looking",
    ThemePath => "theme_path",
    ThemeTitle => "theme_title",
    ThemeWhy => "theme_why",
    ThemeSet => "theme_set",
    LanguagePath => "language_path",
    LanguageTitle => "language_title",
    LanguageWhy => "language_why",
    LanguageSet => "language_set",
    TerminalPath => "terminal_path",
    TerminalTitle => "terminal_title",
    TerminalWhy => "terminal_why",
    TerminalHere => "terminal_here",
    TerminalHereNote => "terminal_here_note",
    TerminalHereWhy => "terminal_here_why",
    TerminalOtherWhy => "terminal_other_why",
    TerminalSet => "terminal_set",
    TerminalSetHere => "terminal_set_here",
    NovaPath => "nova_path",
    NovaTitle => "nova_title",
    NovaNow => "nova_now",
    NovaWhy => "nova_why",
    NovaLooking => "nova_looking",
    NovaNewest => "nova_newest",
    NovaFound => "nova_found",
    NovaOut => "nova_out",
    NovaFailed => "nova_failed",
    NovaInstall => "nova_install",
    NovaInstallNote => "nova_install_note",
    NovaNoFile => "nova_no_file",
    NovaLookAgain => "nova_look_again",
    ListsTitle => "lists_title",
    ListsNote => "lists_note",
    ListsWhy => "lists_why",
    ListsRunning => "lists_running",
    ListsDone => "lists_done",
    ListsFailed => "lists_failed",
    ListsNoStore => "lists_no_store",
    ListsNoCommands => "lists_no_commands",
    OldViewTitle => "old_view_title",
    OldViewNote => "old_view_note",
    OldViewWhy => "old_view_why",
    NewView => "new_view",
    NewViewHint => "new_view_hint",
    MoveTitle => "move_title",
    MovePath => "move_path",
    MoveSub => "move_sub",
    MoveNote => "move_note",
    MoveWaiting => "move_waiting",
    MoveHold => "move_hold",
    MoveAway => "move_away",
    MoveTake => "move_take",
    MoveTakeNote => "move_take_note",
    MoveTaken => "move_taken",
    MoveSave => "move_save",
    MoveSaveNote => "move_save_note",
    MoveSaveDetail => "move_save_detail",
    MoveDrop => "move_drop",
    MoveDropNote => "move_drop_note",
    FindMove => "find_move",
    AppsAddOwn => "apps_add_own",
    AppsAddOwnNote => "apps_add_own_note",
    AppForget => "app_forget",
    AppForgetNote => "app_forget_note",
    AppForgetAsk => "app_forget_ask",
    AppForgetText => "app_forget_text",
    AppForgotten => "app_forgotten",
    SystemBack => "system_back",
    ListsUnreachable => "lists_unreachable",
    WorkBusy => "work_busy",
    OldViewSet => "old_view_set",
    AppAdded => "app_added",
    AppAddedMissing => "app_added_missing",
    PageKeyLook => "page_key_look",
    SearchApps => "search_apps",
    SearchCommands => "search_commands",
    SearchOther => "search_other",
    SearchMore => "search_more",
    PageKeyShow => "page_key_show",
    CmdOfOther => "cmd_of_other",
    FindTheme => "find_theme",
    FindLanguage => "find_language",
    FindSystem => "find_system",
    FindNova => "find_nova",
    FindLists => "find_lists",
    FindTerminal => "find_terminal",
    FindSettings => "find_settings",
    FindHelp => "find_help",
    DrillTitle => "drill_title",
    DrillCount => "drill_count",
    DrillCountDone => "drill_count_done",
    DrillWrong => "drill_wrong",
    DrillReset => "drill_reset",
    DrillResetNote => "drill_reset_note",
    DrillSudo => "drill_sudo",
    DrillNoDocker => "drill_no_docker",
    DrillNoServices => "drill_no_services",
    DrillOwnLogin => "drill_own_login",
    DrillPreparing => "drill_preparing",
    DrillChecking => "drill_checking",
    DrillNotReady => "drill_not_ready",
    DrillNotChecked => "drill_not_checked",
    DrillLeft => "drill_left",
    ExerciseTitle => "exercise_title",
    ExerciseStart => "exercise_start",
    ExerciseAgain => "exercise_again",
    ExerciseStartNote => "exercise_start_note",
    ExerciseHint => "exercise_hint",
    ExerciseHintLabel => "exercise_hint_label",
    ExerciseAnswer => "exercise_answer",
    ExerciseAnswerLabel => "exercise_answer_label",
    ExerciseReset => "exercise_reset",
    ExerciseNext => "exercise_next",
    ExerciseOther => "exercise_other",
    ExerciseRight => "exercise_right",
    ExerciseWrong => "exercise_wrong",
    ShellPlace => "shell_place",
    ShellTask => "shell_task",
    ShellHow => "shell_how",
    ShellFailed => "shell_failed",
    AddPath => "add_path",
    AddAsk => "add_ask",
    AddHow => "add_how",
    AddYours => "add_yours",
    AddListed => "add_listed",
    AddUnknown => "add_unknown",
    AddNoFile => "add_no_file",
    OwnHow => "own_how",
    OwnAdd => "own_add",
    OwnName => "own_name",
    OwnNote => "own_note",
    OwnFolder => "own_folder",
    OwnNoNote => "own_no_note",
    OwnNameAsk => "own_name_ask",
    OwnNoteAsk => "own_note_ask",
    OwnNoteHow => "own_note_how",
    OwnNoteEmpty => "own_note_empty",
    AskHow => "ask_how",
    FolderPath => "folder_path",
    FolderTitle => "folder_title",
    FolderWhy => "folder_why",
    FolderAsk => "folder_ask",
    OwnFolderAsk => "own_folder_ask",
    FolderHow => "folder_how",
    FolderNone => "folder_none",
    FolderSet => "folder_set",
    FolderGone => "folder_gone",
    PageKeyInto => "page_key_into",
    FindFolder => "find_folder",
    NoFolderTitle => "no_folder_title",
    NoFolderText => "no_folder_text",
    NoFolderMake => "no_folder_make",
    NoFolderFailed => "no_folder_failed",
    NovaInstalling => "nova_installing",
    NovaNotInstalled => "nova_not_installed",
    NovaInstalled => "nova_installed",
    NovaNowInstalling => "nova_now_installing",
    FindAdd => "find_add",
    AddSign => "add_sign",
    AddMissing => "add_missing",
    NotSaved => "not_saved",
    HereMissing => "here_missing",
    HereNoTerminal => "here_no_terminal",
    WhyServer => "why_server",
    WhyBadFile => "why_bad_file",
    WhyNoFile => "why_no_file",
    ListsRejected => "lists_rejected",
    StateBroken => "state_broken",
    StateNoHome => "state_no_home",
    OtherNova => "other_nova",
    ToolNotLoaded => "tool_not_loaded",
    WorkNewest => "work_newest",
    SetApplying => "set_applying",
    SetUndoing => "set_undoing",
    SetLooking => "set_looking",
    SetChecking => "set_checking",
    SetChecked => "set_checked",
    SetDone => "set_done",
    SetNotYet => "set_not_yet",
    SetUnseen => "set_unseen",
    SetNotApplied => "set_not_applied",
    SetUndone => "set_undone",
    SetNotUndone => "set_not_undone",
    SetStill => "set_still",
    SetLooked => "set_looked",
    SetRescued => "set_rescued",
    SetNotRescued => "set_not_rescued",
    SetUndoTitle => "set_undo_title",
    SetTryLogin => "set_try_login",
    SetHowToRead => "set_how_to_read",
    HomeSettingsServer => "home_settings_server",
    HomeSettingsDesktop => "home_settings_desktop",
    HomeSettingsWhy => "home_settings_why",
    SettingsText => "settings_text",
    SettingsInside => "settings_inside",
    SettingsInsideMore => "settings_inside_more",
    SetLooksOnly => "set_looks_only",
    SetLookingNow => "set_looking_now",
    FactWhere => "fact_where",
    SetOwnComputer => "set_own_computer",
    SetChangesNothing => "set_changes_nothing",
    FactTakes => "fact_takes",
    SetMinutes => "set_minutes",
    SetRiskLow => "set_risk_low",
    SetRiskMedium => "set_risk_medium",
    FactUndo => "fact_undo",
    SetUndoLater => "set_undo_later",
    FactCare => "fact_care",
    SetCloses => "set_closes",
    SetForeign => "set_foreign",
    SetApply => "set_apply",
    SetRun => "set_run",
    SetUndo => "set_undo",
    PageKeyRun => "page_key_run",
    PageKeyUndo => "page_key_undo",
    PageKeyNext => "page_key_next",
    SetFirst => "set_first",
    SetOwnNote => "set_own_note",
    SetCopyFor => "set_copy_for",
    SetLoggedIn => "set_logged_in",
    SetLockedOut => "set_locked_out",
    SetToList => "set_to_list",
    SetMoreLines => "set_more_lines",
    SetLookAgain => "set_look_again",
    SetCopyUndo => "set_copy_undo",
    SetupPath => "setup_path",
    SetupPathDesktop => "setup_path_desktop",
    SetupTitle => "setup_title",
    SetupTitleDesktop => "setup_title_desktop",
    SetupTitlePhone => "setup_title_phone",
    SetupText => "setup_text",
    SetupSkipped => "setup_skipped",
    SetupSkip => "setup_skip",
    SetupUnskip => "setup_unskip",
    SetupNever => "setup_never",
    SetupNext => "setup_next",
    SetupNextName => "setup_next_name",
    PageKeySkip => "page_key_skip",
    HomeSetupNote => "home_setup_note",
    HomeSetupDone => "home_setup_done",
    HomeSetupAll => "home_setup_all",
    HomeSetupSkipped => "home_setup_skipped",
    HomeSetupDetail => "home_setup_detail",
    HomeSetupDetailDesktop => "home_setup_detail_desktop",
    HomeSetupDetailPhone => "home_setup_detail_phone",
    HomeSuggestOne => "home_suggest_one",
    HomeSuggestMany => "home_suggest_many",
    HomeChoose => "home_choose",
    HomeRoot => "home_root",
    HomeRootShort => "home_root_short",
    FindSetup => "find_setup",
    FindSetupDesktop => "find_setup_desktop",
    RootOpen => "root_open",
    FactRights => "fact_rights",
    DeskPath => "desk_path",
    DeskPathHere => "desk_path_here",
    DeskTitle => "desk_title",
    DeskNote => "desk_note",
    DeskHere => "desk_here",
    DeskHereNote => "desk_here_note",
    DeskHereSub => "desk_here_sub",
    DeskServer => "desk_server",
    DeskLooking => "desk_looking",
    DeskNone => "desk_none",
    DeskFolder => "desk_folder",
    DeskImageNote => "desk_image_note",
    DeskPreview => "desk_preview",
    DeskPreviewNote => "desk_preview_note",
    DeskWeb => "desk_web",
    DeskVisit => "desk_visit",
    DeskVisited => "desk_visited",
    DeskFindLinux => "desk_find_linux",
    DeskFindMac => "desk_find_mac",
    DeskFindWindows => "desk_find_windows",
    FindDesk => "find_desk",
    FindDeskHere => "find_desk_here",
    RootNoSudo => "root_no_sudo",
    RootNotAdmin => "root_not_admin",
    RootNextLogin => "root_next_login",
    RootRefused => "root_refused",
    RootPassword => "root_password",
    RootWindows => "root_windows",
    RootWindowsOpen => "root_windows_open",
    RootWindowsAsk => "root_windows_ask",
    RootWindowsOpened => "root_windows_opened",
    RootWindowsRefused => "root_windows_refused",
    RootMac => "root_mac",
    PageKeyAnswer => "page_key_answer",
    SetExample => "set_example",
    SetRootKeys => "set_root_keys",
    AnswerKeys => "answer_keys",
    AnswerAllAdmins => "answer_all_admins",
    AnswerUniversal => "answer_universal",
    AnswerWebsite => "answer_website",
    AnswerListening => "answer_listening",
    AnswerPublished => "answer_published",
    AnswerInside => "answer_inside",
    AnswerOwnTopic => "answer_own_topic",
    AnswerTcp => "answer_tcp",
    AnswerUdp => "answer_udp",
    AnswerFailed => "answer_failed",
    AnswerRunning => "answer_running",
    AnswerStopped => "answer_stopped",
    AnswerAtBoot => "answer_at_boot",
    AnswerFree => "answer_free",
    AnswerNoDisk => "answer_no_disk",
    RepairsPath => "repairs_path",
    RepairsTitle => "repairs_title",
    RepairsText => "repairs_text",
    RepairsNote => "repairs_note",
    RepairsDetail => "repairs_detail",
    FindRepairs => "find_repairs",
    ChecksPath => "checks_path",
    ChecksTitle => "checks_title",
    ChecksText => "checks_text",
    ChecksWhen => "checks_when",
    ChecksRun => "checks_run",
    ChecksNote => "checks_note",
    ChecksDetail => "checks_detail",
    ChecksDetailMac => "checks_detail_mac",
    FindChecks => "find_checks",
    NewsHeading => "news_heading",
    NewsNone => "news_none",
    NewsDoors => "news_doors",
    NewsPeople => "news_people",
    NewsAdmins => "news_admins",
    NewsKnown => "news_known",
    NewsKnownDetail => "news_known_detail",
    ReportHeading => "report_heading",
    ReportSave => "report_save",
    ReportNote => "report_note",
    ReportDetail => "report_detail",
    ReportFile => "report_file",
    ReportTitle => "report_title",
    ReportUnseen => "report_unseen",
    ReportFix => "report_fix",
    ReportEnd => "report_end",
    SetRemoves => "set_removes",
    SetFreed => "set_freed",
    SetFreedSome => "set_freed_some",
    SpaceFree => "space_free",
    SpaceNote => "space_note",
    SpaceClean => "space_clean",
    SpaceEach => "space_each",
    SpaceLook => "space_look",
    SpaceEmpty => "space_empty",
    SpaceRun => "space_run",
    SpaceOneByOne => "space_one_by_one",
    FactKept => "fact_kept",
    SpaceKept => "space_kept",
    FactSkipped => "fact_skipped",
    SpaceNoRights => "space_no_rights",
    PageKeyTurnOff => "page_key_turn_off",
    PageKeyTurnOn => "page_key_turn_on",
    PageKeyHold => "page_key_hold",
    PageKeyFree => "page_key_free",
    StartPath => "start_path",
    StartTitle => "start_title",
    StartNote => "start_note",
    StartNoteServer => "start_note_server",
    StartDetail => "start_detail",
    StartSub => "start_sub",
    StartSubNone => "start_sub_none",
    StartSubServer => "start_sub_server",
    StartOn => "start_on",
    StartOff => "start_off",
    StartYours => "start_yours",
    StartServices => "start_services",
    StartParts => "start_parts",
    StartPartsRow => "start_parts_row",
    StartPartsNote => "start_parts_note",
    StartPartsWhy => "start_parts_why",
    StartGuards => "start_guards",
    StartRunning => "start_running",
    StartWaiting => "start_waiting",
    StartStopped => "start_stopped",
    StartFailed => "start_failed",
    StartWhenOff => "start_when_off",
    StartWhenOn => "start_when_on",
    StartServiceOff => "start_service_off",
    StartServiceOn => "start_service_on",
    StartRuns => "start_runs",
    StartTurningOn => "start_turning_on",
    StartTurningOff => "start_turning_off",
    StartIsOn => "start_is_on",
    StartIsOff => "start_is_off",
    StartNotChanged => "start_not_changed",
    StartStillRuns => "start_still_runs",
    StartNotYet => "start_not_yet",
    StartElsewhere => "start_elsewhere",
    StartElsewhereRow => "start_elsewhere_row",
    StartElsewhereWhy => "start_elsewhere_why",
    StartOpened => "start_opened",
    StartLooking => "start_looking",
    StartNone => "start_none",
    FindStartup => "find_startup",
    ChangesPath => "changes_path",
    ChangesTitle => "changes_title",
    ChangesNote => "changes_note",
    ChangesSub => "changes_sub",
    ChangesNone => "changes_none",
    ChangesToday => "changes_today",
    ChangesWeek => "changes_week",
    ChangesOlder => "changes_older",
    ChangesInstalled => "changes_installed",
    ChangesUpdated => "changes_updated",
    ChangesRemoved => "changes_removed",
    ChangesApplied => "changes_applied",
    ChangesUndone => "changes_undone",
    ChangesOn => "changes_on",
    ChangesOff => "changes_off",
    ChangesHeld => "changes_held",
    ChangesFreed => "changes_freed",
    ChangesPartly => "changes_partly",
    AgoNow => "ago_now",
    AgoMinutes => "ago_minutes",
    AgoHours => "ago_hours",
    AgoDays => "ago_days",
    AgoMonths => "ago_months",
    FindChanges => "find_changes",
    StopUnknown => "stop_unknown",
    StopAsked => "stop_asked",
    StopRestarted => "stop_restarted",
    StopCut => "stop_cut",
    StopCutWhy => "stop_cut_why",
    StopMemory => "stop_memory",
    StopCrash => "stop_crash",
    StopCrashCode => "stop_crash_code",
    StopHeat => "stop_heat",
    StopAsleep => "stop_asleep",
    StopHeld => "stop_held",
    StopNoPower => "stop_no_power",
    StopCode => "stop_code",
    StopWho => "stop_who",
    StopByButton => "stop_by_button",
    StopByUpdates => "stop_by_updates",
    StopByUnknown => "stop_by_unknown",
    StopLast => "stop_last",
    StopBack => "stop_back",
    StopRam => "stop_ram",
    StopKilled => "stop_killed",
    DoorsOutside => "doors_outside",
    DoorsNoneOutside => "doors_none_outside",
    DoorsInside => "doors_inside",
    DoorsDocker => "doors_docker",
    DoorPort => "door_port",
    DoorProgram => "door_program",
    DoorOwner => "door_owner",
    DoorHidden => "door_hidden",
    DoorService => "door_service",
    DoorContainer => "door_container",
    DisksGood => "disks_good",
    DisksWorn => "disks_worn",
    DisksFailing => "disks_failing",
    DisksSilent => "disks_silent",
    DiskGood => "disk_good",
    DiskWorn => "disk_worn",
    DiskFailing => "disk_failing",
    DiskSilent => "disk_silent",
    DiskBad => "disk_bad",
    DiskUsed => "disk_used",
    ImagesGood => "images_good",
    ImagesSomeUnknown => "images_some_unknown",
    ImagesUnknown => "images_unknown",
    ImagesNew => "images_new",
    ImageSame => "image_same",
    ImageNewer => "image_newer",
    ImageVersion => "image_version",
    ImageWaiting => "image_waiting",
    ImageUnknown => "image_unknown",
    ImageLocal => "image_local",
    ImageFixed => "image_fixed",
    ImagesHow => "images_how",
    ImagesVersionHow => "images_version_how",
    ImagesAloneHow => "images_alone_how",
    SetRemovesMore => "set_removes_more",
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_aliases_and_unknown_fall_back_to_tr() {
        assert_eq!(Language::parse("en").id(), "en");
        assert_eq!(Language::parse("KK").id(), "kk");
        assert_eq!(Language::parse(" English ").id(), "en");
        assert_eq!(Language::parse("türkmençe").id(), "tk");
        assert_eq!(Language::parse("xyz"), Language::TR);
        assert_eq!(Language::parse(""), Language::TR);
        assert_eq!(Language::default(), Language::TR);
    }

    #[test]
    fn cycle_visits_every_language() {
        let mut lang = Language::TR;
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..Language::all().len() {
            seen.insert(lang.id());
            lang = lang.next();
        }
        assert_eq!(seen.len(), Language::all().len());
        assert_eq!(lang, Language::TR);
    }

    #[test]
    fn every_language_has_distinct_settings_label() {
        let labels: std::collections::BTreeSet<_> =
            Language::all().iter().map(|l| l.t(Msg::Settings)).collect();
        // Settings labels must be unique across every language.
        assert_eq!(labels.len(), Language::all().len());
    }

    #[test]
    fn error_prefix_detection_covers_all_langs() {
        for lang in Language::all() {
            let msg = format!("{} boom", lang.t(Msg::ErrorPrefix));
            assert!(Language::is_error_message(&msg), "{}", lang.id());
        }
        assert!(!Language::is_error_message("ok"));
    }

    #[test]
    fn en_touched_chrome_has_no_turkish_leftovers() {
        let keys = [
            Msg::EmptyToolsFavorites,
            Msg::EmptyToolsSearch,
            Msg::EmptyToolsCategory,
            Msg::NoToolSelected,
            Msg::LabelVersion,
            Msg::LabelTrust,
            Msg::LabelSignature,
            Msg::LabelInstall,
            Msg::LabelSource,
            Msg::LabelNotes,
            Msg::LabelUsageExamples,
            Msg::LabelLicense,
            Msg::LabelArchitecture,
            Msg::LabelPlatform,
            Msg::LabelCommand,
            Msg::Unspecified,
            Msg::StatusInstalled,
            Msg::StatusInstallable,
            Msg::ArchUnsupported,
            Msg::LinkOpenHint,
            Msg::StoreInstallFooterHint,
            Msg::HideCommandDrafts,
            Msg::HintFooterTools,
            Msg::HintFooterCommands,
            Msg::ModalNoNovaBinary,
            Msg::ModalNoLaunchAttempts,
            Msg::CommandsLocalKind,
            Msg::EmptyLocalCommands,
        ];
        let leftovers = [
            "Henüz",
            "Favoriler",
            "Sürüm:",
            "Güven:",
            "İmza:",
            "Kurulum:",
            "Lisans:",
            "Mimari:",
            "belirtilmemiş",
            "desteklenmiyor",
            "Notlar:",
            "Kullanım örnekleri",
            "Aramayla",
            "Bu kategoride",
            "Taslak komutları",
            "başlatma denemesi",
            "ikilisi yok",
            "PATH stub",
            "favorilere",
        ];
        for key in keys {
            let s = Language::parse("en").t(key);
            for bad in leftovers {
                assert!(
                    !s.contains(bad),
                    "EN Msg::{key:?} still contains TR leftover {bad:?}: {s:?}"
                );
            }
        }
    }

    #[test]
    fn languages_keep_their_picker_order() {
        // Yeni dil dosyaları eklenebilir; mevcut yedi dilin sırası korunur.
        let shipped = ["tr", "en", "ru", "az", "uz", "kk", "tk"];
        let ids: Vec<_> = Language::all()
            .iter()
            .map(|l| l.id())
            .filter(|id| shipped.contains(id))
            .collect();
        assert_eq!(ids, shipped);
        assert_eq!(Language::all()[0], Language::TR);
        for (i, lang) in Language::all().iter().enumerate() {
            assert_eq!(lang.index(), i);
        }
        assert_eq!(Language::TR.next().id(), "en");
    }

    #[test]
    fn msg_keys_are_unique() {
        let keys: std::collections::BTreeSet<_> = Msg::ALL.iter().map(|m| m.key()).collect();
        assert_eq!(keys.len(), Msg::ALL.len());
        for (i, m) in Msg::ALL.iter().enumerate() {
            assert_eq!(*m as usize, i, "Msg::ALL sırası enum sırasıyla aynı olmalı");
        }
    }

    /// Gömülü her dil dosyası eksiksiz ve tutarlı olmalı.
    #[test]
    fn embedded_locale_files_are_complete() {
        use crate::catalog::CATEGORIES;
        use crate::store::STORE_CATEGORIES;
        use std::collections::BTreeSet;

        let base = locale::parse_file(
            locale::EMBEDDED_LOCALES
                .iter()
                .find(|(stem, _)| *stem == locale::BASE_ID)
                .expect("tr.toml gömülü olmalı")
                .1,
        )
        .expect("tr.toml ayrıştırılmalı");
        let base_banks: BTreeSet<_> = base.bank_categories.keys().cloned().collect();
        let msg_keys: BTreeSet<_> = Msg::ALL.iter().map(|m| m.key().to_string()).collect();
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut aliases = BTreeSet::new();

        assert_eq!(locale::EMBEDDED_LOCALES.len(), Language::all().len());
        for (stem, src) in locale::EMBEDDED_LOCALES {
            let file =
                locale::parse_file(src).unwrap_or_else(|e| panic!("assets/i18n/{stem}.toml: {e}"));
            assert_eq!(
                file.meta.id, *stem,
                "{stem}: meta.id dosya adıyla aynı olmalı"
            );
            assert!(ids.insert(file.meta.id.clone()), "{stem}: id tekrarı");
            assert!(names.insert(file.meta.name.clone()), "{stem}: ad tekrarı");
            for alias in &file.meta.aliases {
                assert_eq!(
                    alias,
                    &alias.trim().to_lowercase(),
                    "{stem}: alias küçük harf"
                );
                assert!(
                    aliases.insert(alias.clone()),
                    "{stem}: alias tekrarı {alias}"
                );
            }

            let ui: BTreeSet<_> = file.ui.keys().cloned().collect();
            let missing: Vec<_> = msg_keys.difference(&ui).collect();
            let unknown: Vec<_> = ui.difference(&msg_keys).collect();
            assert!(
                missing.is_empty(),
                "{stem}: eksik [ui] anahtarları {missing:?}"
            );
            assert!(
                unknown.is_empty(),
                "{stem}: bilinmeyen [ui] anahtarları {unknown:?}"
            );

            for (section, map, expected) in [
                ("catalog_short", &file.catalog_short, CATEGORIES),
                ("catalog_full", &file.catalog_full, CATEGORIES),
                ("store_categories", &file.store_categories, STORE_CATEGORIES),
            ] {
                let have: BTreeSet<_> = map.keys().map(String::as_str).collect();
                let want: BTreeSet<_> = expected.iter().copied().collect();
                assert_eq!(have, want, "{stem}: [{section}] kategori kimlikleri");
            }
            let banks: BTreeSet<_> = file.bank_categories.keys().cloned().collect();
            assert_eq!(
                banks, base_banks,
                "{stem}: [bank_categories] tr.toml ile aynı olmalı"
            );
        }
        for id in &ids {
            assert!(!aliases.contains(id), "{id}: başka dilin takma adı olamaz");
        }
    }
}
