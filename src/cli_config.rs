use std::collections::{BTreeMap, HashMap, HashSet, hash_map::Entry};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::config::{Config, ConfigSource};
use crate::file_discovery::{ExcludeFilter, collect_julia_files_filtered};
use crate::incremental::normalize_path;

/// A set of targets sharing a configuration and the same configured or
/// conventional script entry points.
pub(crate) struct ConfiguredFiles {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) config: Arc<Config>,
    pub(crate) entries: Vec<PathBuf>,
}

pub(crate) struct CliConfig {
    cwd: PathBuf,
    explicit: Option<PathBuf>,
    no_config: bool,
    extra_exclude: Vec<String>,
    force_exclude: bool,
    directories: HashMap<PathBuf, ConfigSource>,
    configs: HashMap<ConfigSource, Arc<Config>>,
    filters: HashMap<ConfigSource, ExcludeFilter>,
}

impl CliConfig {
    pub(crate) fn new(
        explicit: Option<PathBuf>,
        no_config: bool,
        extra_exclude: Vec<String>,
        force_exclude: bool,
    ) -> Result<Self, String> {
        Ok(Self {
            cwd: std::env::current_dir().map_err(|error| error.to_string())?,
            explicit: explicit.as_deref().map(normalize_path),
            no_config,
            extra_exclude,
            force_exclude,
            directories: HashMap::new(),
            configs: HashMap::new(),
            filters: HashMap::new(),
        })
    }

    /// The caller can supply a file that exists only in a buffer.
    pub(crate) fn for_file(
        &mut self,
        path: Option<&Path>,
    ) -> Result<(Arc<Config>, ConfigSource), String> {
        let directory = path
            .map(normalize_path)
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| self.cwd.clone());
        let source = self.source(&directory);
        let config = self.load(&source)?;
        Ok((Arc::clone(config), source))
    }

    pub(crate) fn excludes_stdin(
        &mut self,
        path: Option<&Path>,
        source: &ConfigSource,
    ) -> Result<bool, String> {
        let filter = self.filter(source)?;
        Ok(path.is_some_and(|path| filter.force_excludes(&normalize_path(path))))
    }

    /// Resolve and validate configs before any command writes files.
    pub(crate) fn discover(self, paths: &[PathBuf]) -> Result<Vec<ConfiguredFiles>, String> {
        let discovery = Arc::new(Mutex::new((self, None)));
        let filters = Arc::clone(&discovery);
        let files = collect_julia_files_filtered(paths, move |path, is_dir, explicit| {
            let mut state = filters.lock().unwrap();
            if state.1.is_some() {
                return false;
            }
            match state.0.includes(path, is_dir, explicit) {
                Ok(include) => include,
                Err(error) => {
                    state.1 = Some(error);
                    false
                }
            }
        });

        let (mut discovery, error) = Arc::into_inner(discovery).unwrap().into_inner().unwrap();
        if let Some(error) = error {
            return Err(error);
        }

        let mut entries_by_directory = HashMap::new();
        let mut groups = Vec::<ConfiguredFiles>::new();
        let mut group_ids = HashMap::new();
        let mut seen = HashSet::new();
        for path in files.map_err(|error| error.to_string())? {
            let absolute = normalize_path(&path);
            if !seen.insert(absolute.clone()) {
                continue;
            }
            let directory = absolute.parent().unwrap_or(&absolute);
            let source = discovery.source(directory);
            let config = discovery.load(&source)?;
            let entries = match entries_by_directory.entry(directory.to_path_buf()) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(
                    config
                        .project
                        .resolved_entry_points(&source, directory)
                        .map_err(|error| error.to_string())?,
                ),
            };
            let index = *group_ids
                .entry((source, entries.clone()))
                .or_insert_with(|| {
                    let index = groups.len();
                    groups.push(ConfiguredFiles {
                        files: Vec::new(),
                        config: Arc::clone(config),
                        entries: entries.clone(),
                    });
                    index
                });
            groups[index].files.push(path);
        }
        Ok(groups)
    }

    fn includes(&mut self, path: &Path, is_dir: bool, explicit: bool) -> Result<bool, String> {
        let path = normalize_path(path);
        // Decide whether to enter a child using its parent's settings.
        // Explicit directory arguments start a new walk at that directory.
        let directory = if is_dir && explicit {
            path.as_path()
        } else {
            path.parent().unwrap_or(&path)
        };
        let source = self.source(directory);
        let exclude = self.filter(&source)?;
        Ok(if explicit {
            is_dir || !exclude.force_excludes(&path)
        } else {
            !exclude.is_excluded(&path, is_dir)
        })
    }

    fn source(&mut self, directory: &Path) -> ConfigSource {
        let directory = if self.no_config || self.explicit.is_some() {
            self.cwd.as_path()
        } else {
            directory
        };
        self.directories
            .entry(directory.to_path_buf())
            .or_insert_with(|| {
                ConfigSource::for_directory(self.explicit.as_deref(), self.no_config, directory)
            })
            .clone()
    }

    fn load(&mut self, source: &ConfigSource) -> Result<&Arc<Config>, String> {
        match self.configs.entry(source.clone()) {
            Entry::Occupied(entry) => Ok(entry.into_mut()),
            Entry::Vacant(entry) => {
                let (config, warnings) = source.load().map_err(|error| error.to_string())?;
                for warning in warnings {
                    eprintln!("warning: {warning}");
                }
                Ok(entry.insert(Arc::new(config)))
            }
        }
    }

    fn filter(&mut self, source: &ConfigSource) -> Result<&ExcludeFilter, String> {
        self.load(source)?;
        match self.filters.entry(source.clone()) {
            Entry::Occupied(entry) => Ok(entry.into_mut()),
            Entry::Vacant(entry) => {
                let filter = self.configs[source]
                    .exclude_filter(source, &self.cwd, &self.extra_exclude)
                    .map_err(|error| error.to_string())?
                    .with_force_exclude(self.force_exclude);
                Ok(entry.insert(filter))
            }
        }
    }
}

/// Targets sharing entry points use the same syntax contexts even if their
/// formatting or lint settings differ.
pub(crate) fn files_by_entries(groups: &[ConfiguredFiles]) -> BTreeMap<&[PathBuf], Vec<PathBuf>> {
    let mut by_entries = BTreeMap::<_, Vec<_>>::new();
    for group in groups {
        by_entries
            .entry(group.entries.as_slice())
            .or_default()
            .extend(group.files.iter().cloned());
    }
    for files in by_entries.values_mut() {
        files.sort();
    }
    by_entries
}
