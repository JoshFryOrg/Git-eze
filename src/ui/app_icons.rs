//! The icon pictures built into the program: the ones [`super::icons`] names, and the kit's own
//! small set for its components. The kit's full catalogue is 1,830 pictures, nearly all of them
//! unused here, and each was in every download (2026-12-22).

use std::borrow::Cow;

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::{AssetSource, Result, SharedString};

icon_assets!(
    Ours,
    [
        AppWindow,
        Archive,
        ArchiveRestore,
        ArrowDown,
        ArrowDownToLine,
        ArrowLeft,
        ArrowUp,
        ArrowUpDown,
        ArrowUpFromLine,
        Bandage,
        Baseline,
        Bell,
        Bookmark,
        Bug,
        CaseLower,
        CaseSensitive,
        Check,
        Cherry,
        ChevronDown,
        ChevronRight,
        CircleCheck,
        CircleDot,
        CirclePlay,
        ClipboardPaste,
        Cloud,
        CloudDownload,
        CloudOff,
        CloudUpload,
        Columns2,
        Combine,
        Copy,
        Crosshair,
        Dot,
        Download,
        Ellipsis,
        ExternalLink,
        Eye,
        EyeOff,
        FastForward,
        File,
        FileInput,
        FileMinus,
        FilePen,
        FilePlus,
        FileText,
        FileX,
        Folder,
        FolderDown,
        FolderGit2,
        FolderOpen,
        FolderPlus,
        FolderSearch,
        GitBranchPlus,
        GitCommitVertical,
        GitCompare,
        GitFork,
        GitMerge,
        GitPullRequest,
        GitPullRequestArrow,
        Laptop,
        Layers,
        Link2,
        List,
        ListFilter,
        ListTree,
        Lock,
        LogIn,
        MessageCircleQuestionMark,
        MessageSquareDiff,
        MessageSquarePlus,
        Minus,
        MonitorCloud,
        MoveDown,
        MoveUp,
        Navigation,
        Package,
        PanelLeft,
        PanelTop,
        Pause,
        Pencil,
        PencilLine,
        Pin,
        PinOff,
        Play,
        Plus,
        Redo2,
        RefreshCw,
        Regex,
        Reply,
        Rewind,
        RotateCcw,
        RotateCcwClock,
        RotateCcwSquare,
        Rows2,
        Save,
        Scissors,
        Search,
        Server,
        Settings,
        SlidersHorizontal,
        Space,
        Sparkles,
        SquareArrowOutUpRight,
        SquarePlus,
        SquareTerminal,
        Tag,
        TextAlignStart,
        TextCursorInput,
        TextWrap,
        Trash,
        TreePine,
        TriangleAlert,
        Undo2,
        UndoDot,
        Unlink,
        Upload,
        UserPlus,
        UserSearch,
        Volume2,
        VolumeX,
        WandSparkles,
        WholeWord,
        Workflow,
        X,
        Zap,
    ]
);

/// What `main` gives the window toolkit as its pictures.
pub struct AppIcons;

impl AssetSource for AppIcons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Ours.load(path)? {
            Some(picture) => Ok(Some(picture)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut all = Ours.list(path)?;
        all.extend(Assets.list(path)?);
        all.sort();
        all.dedup();
        Ok(all)
    }
}
