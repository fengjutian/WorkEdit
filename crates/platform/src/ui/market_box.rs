//! The box that lists the extensions of the markets.
//!
//! Installing an extension by its id is only for a person who knows the id.
//! A market says what there is to install, and this box shows it: the name
//! of every extension, the version, and the market it comes from.
//!
//! An extension that is already installed says so: a person who picks it
//! again is told that it is there, instead of being told that it went wrong.
//!
//! The box is a thing of its own: it has no window in it, and it does not
//! know what happens to the extension that is picked.

/// How an extension of a market stands at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketState {
    /// It is not in the editor yet.
    NotInstalled,
    /// It is being installed: the download is on its way.
    Installing,
    /// It is in the editor.
    Installed,
}

/// One extension of a market, as the box shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarketItem {
    /// The id the extension is known by: `publisher.name`.
    pub id: String,
    /// The name the person reads.
    pub name: String,
    /// The version it says about itself.
    pub version: String,
    /// What it is for, when the market says.
    pub description: String,
    /// The market it comes from.
    pub market: String,
    /// How it stands at the moment.
    pub state: MarketState,
}

impl MarketItem {
    /// An extension of a market that is not installed yet.
    pub fn new(id: &str, name: &str, version: &str, market: &str) -> Self {
        MarketItem {
            id: id.to_owned(),
            name: name.to_owned(),
            version: version.to_owned(),
            description: String::new(),
            market: market.to_owned(),
            state: MarketState::NotInstalled,
        }
    }
}

/// The box that lists the extensions of the markets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarketBox {
    /// The extensions of the markets, in the order they are shown.
    items: Vec<MarketItem>,
    /// Which one is picked, counted from the first one.
    selected: usize,
}

impl MarketBox {
    /// Opens the box with the extensions of the markets.
    pub fn new(items: Vec<MarketItem>) -> Self {
        MarketBox {
            items,
            selected: 0,
        }
    }

    /// The extensions the box shows.
    pub fn items(&self) -> &[MarketItem] {
        &self.items
    }

    /// Which one is picked, counted from the first one.
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The one that is picked.
    pub fn selected_item(&self) -> Option<&MarketItem> {
        self.items.get(self.selected)
    }

    /// Picks the one after this one.
    ///
    /// The last one is the end of the list: there is nothing after it.
    pub fn select_next(&mut self) {
        if self.selected + 1 < self.items.len() {
            self.selected += 1;
        }
    }

    /// Picks the one before this one.
    ///
    /// The first one is the beginning of the list: there is nothing before it.
    pub fn select_previous(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    /// Says that the extension is being installed.
    ///
    /// It says whether that changed anything: an extension that is already
    /// installed is left alone.
    pub fn mark_installing(&mut self, id: &str) -> bool {
        match self.items.iter_mut().find(|item| item.id == id) {
            Some(item) if item.state == MarketState::NotInstalled => {
                item.state = MarketState::Installing;
                true
            }
            _ => false,
        }
    }

    /// Says that the extension is in the editor.
    ///
    /// It says whether that changed anything.
    pub fn mark_installed(&mut self, id: &str) -> bool {
        match self.items.iter_mut().find(|item| item.id == id) {
            Some(item) => {
                item.state = MarketState::Installed;
                true
            }
            None => false,
        }
    }

    /// Says that the extension is not being installed any more.
    ///
    /// A download that failed has to be tried again, so the extension goes
    /// back to being one that is not installed.
    ///
    /// It says whether that changed anything.
    pub fn mark_not_installing(&mut self, id: &str) -> bool {
        match self.items.iter_mut().find(|item| item.id == id) {
            Some(item) if item.state == MarketState::Installing => {
                item.state = MarketState::NotInstalled;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An extension in the box.
    fn an_item(name: &str) -> MarketItem {
        MarketItem::new(
            &format!("codeweaver.{name}"),
            name,
            "1.0.0",
            "https://example.org/index.json",
        )
    }

    /// A box with two extensions in it.
    fn a_box() -> MarketBox {
        MarketBox::new(vec![an_item("one"), an_item("two")])
    }

    #[test]
    fn a_new_box_picks_the_first_extension() {
        let box_ = a_box();
        assert_eq!(box_.selected(), 0);
        assert_eq!(
            box_.selected_item().map(|item| item.name.as_str()),
            Some("one")
        );
    }

    #[test]
    fn the_extension_after_the_one_that_is_picked_is_picked() {
        let mut box_ = a_box();
        box_.select_next();
        assert_eq!(
            box_.selected_item().map(|item| item.name.as_str()),
            Some("two")
        );
    }

    #[test]
    fn the_end_of_the_list_is_the_end() {
        let mut box_ = a_box();
        box_.select_next();
        box_.select_next();
        assert_eq!(box_.selected(), 1, "there is nothing after the last one");
        box_.select_previous();
        box_.select_previous();
        assert_eq!(box_.selected(), 0, "there is nothing before the first one");
    }

    #[test]
    fn a_box_with_nothing_in_it_picks_nothing() {
        let box_ = MarketBox::new(Vec::new());
        assert!(box_.selected_item().is_none());
        assert!(box_.items().is_empty());
    }

    #[test]
    fn an_extension_that_is_being_installed_is_not_installed_yet() {
        let mut box_ = a_box();
        assert!(box_.mark_installing("codeweaver.one"));
        assert_eq!(
            box_.items()[0].state,
            MarketState::Installing,
            "the extension is on its way"
        );
        assert!(
            !box_.mark_installing("codeweaver.one"),
            "it is not on its way twice"
        );
    }

    #[test]
    fn an_extension_that_could_not_be_installed_may_be_tried_again() {
        let mut box_ = a_box();
        box_.mark_installing("codeweaver.one");
        assert!(box_.mark_not_installing("codeweaver.one"));
        assert_eq!(
            box_.items()[0].state,
            MarketState::NotInstalled,
            "the extension may be picked again"
        );
    }

    #[test]
    fn an_extension_that_is_installed_is_not_installed_again() {
        let mut box_ = a_box();
        assert!(box_.mark_installed("codeweaver.one"));
        assert_eq!(box_.items()[0].state, MarketState::Installed);
        assert!(
            !box_.mark_installing("codeweaver.one"),
            "an extension that is there is not installed again"
        );
    }
}
