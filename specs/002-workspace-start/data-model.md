# Data Model: Set Up a Workspace and Start an Application

- **Workspace**
  - Fields: `root: PathBuf`, `in_git: bool`.
  - Rule: `root` is found as described in research ("Workspace and git discovery").
- **Slug**
  - A non-empty folder name made from one argument (spec FR-005).
  - Rule: matches `^[a-z0-9]+(-[a-z0-9]+)*$`. A company slug of `bank` is rejected (FR-006).
- **BankFile**
  - Fields: `name: &'static str` (the file name), `title: &'static str` (the heading).
  - The fixed list of eight is in spec FR-002. The resume has no title and is created empty
    (FR-003).
- **Report**
  - Fields: `created: Vec<PathBuf>`, `skipped: Vec<PathBuf>`, `next: Vec<String>`.
  - Paths are relative to `Workspace.root`. Folders are listed with a trailing `/`.
  - Order of printing: FR-008.
