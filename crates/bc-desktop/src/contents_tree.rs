//! The tree of the help window's contents. On Windows it is a tree view. wxWidgets draws that control itself on Linux
//! and macOS, where a screen reader finds nothing in it; there it is a data view tree, the system's own (GtkTreeView,
//! NSOutlineView).

use wxdragon::prelude::*;

#[cfg(not(windows))]
type Tree = DataViewTreeCtrl;
#[cfg(not(windows))]
type Item = DataViewItem;
#[cfg(windows)]
type Tree = TreeCtrl;
#[cfg(windows)]
type Item = TreeItemId;

pub struct ContentsTree {
    pub tree: Tree,
    /// The entries, by number, and the entry each stands under.
    items: Vec<Item>,
    #[cfg(target_os = "linux")]
    parents: Vec<Option<usize>>,
}

impl ContentsTree {
    /// The tree in `panel` with `entries`: how deep each stands, and its name.
    pub fn build(panel: &Panel, entries: &[(usize, String)]) -> ContentsTree {
        #[cfg(windows)]
        let tree = Tree::builder(panel).with_style(TreeCtrlStyle::HasButtons | TreeCtrlStyle::HideRoot | TreeCtrlStyle::LinesAtRoot).build();
        #[cfg(not(windows))]
        let tree = Tree::builder(panel).build();
        #[cfg(windows)]
        let Some(root) = tree.add_root("Help", None, None) else { return ContentsTree { tree, items: Vec::new() } };
        #[cfg(not(windows))]
        let root = DataViewItem::from_id_ptr(std::ptr::null::<u8>());
        let mut items: Vec<Item> = Vec::new();
        // The entries that hold the next one, by number, outermost first.
        let mut open: Vec<usize> = Vec::new();
        #[cfg(target_os = "linux")]
        let mut parents = Vec::new();
        for (n, (depth, name)) in entries.iter().enumerate() {
            open.truncate(*depth);
            let parent = open.last().map_or(&root, |p| &items[*p]);
            #[cfg(windows)]
            let Some(item) = tree.append_item_with_data(parent, name, n, None, None) else { break };
            #[cfg(not(windows))]
            let item = if entries.get(n + 1).is_some_and(|next| next.0 > *depth) {
                tree.append_container(parent, name, -1, -1)
            } else {
                tree.append_item(parent, name, -1)
            };
            items.push(item);
            #[cfg(target_os = "linux")]
            parents.push(open.last().copied());
            open.push(n);
        }
        ContentsTree {
            tree,
            items,
            #[cfg(target_os = "linux")]
            parents,
        }
    }

    /// The number of the entry chosen.
    pub fn chosen(&self) -> Option<usize> {
        #[cfg(windows)]
        return self.tree.get_selection().and_then(|i| self.tree.get_custom_data(&i)).and_then(|d| d.downcast_ref::<usize>().copied());
        #[cfg(not(windows))]
        {
            let id = self.tree.get_selection()?.get_id::<u8>()?;
            self.items.iter().position(|i| i.get_id::<u8>() == Some(id))
        }
    }

    /// Chooses entry `n` and opens the books it is in.
    pub fn choose(&self, n: usize) {
        let Some(item) = self.items.get(n) else { return };
        self.tree.ensure_visible(item);
        #[cfg(windows)]
        self.tree.select_item(item);
        #[cfg(not(windows))]
        unsafe {
            wxdragon_sys::wxd_DataViewCtrl_SetCurrentItem(self.tree.handle_ptr(), **item)
        };
    }

    /// `f` is called when another entry is chosen.
    pub fn on_choice(&self, f: impl Fn() + 'static) {
        self.tree.on_selection_changed(move |_| f());
    }

    /// The Right arrow opens a book, or goes to its first entry; the Left arrow closes it, or goes to the book the entry
    /// is in. The other systems' trees do this by themselves; GTK's wants Shift with the arrows. True when it was done.
    #[cfg(target_os = "linux")]
    pub fn arrow(&self, right: bool) -> bool {
        let Some(n) = self.chosen() else { return false };
        let (item, open) = (&self.items[n], self.tree.is_expanded(&self.items[n]));
        let book = self.tree.is_container(item);
        match (right, book && open) {
            (true, false) if book => self.tree.expand(item),
            (true, true) => self.choose(n + 1),
            (false, true) => self.tree.collapse(item),
            (false, false) => match self.parents[n] {
                Some(p) => self.choose(p),
                None => return false,
            },
            _ => return false,
        }
        true
    }
}
