// Wrap — GPL-3.0-only.
//! Ties it all together: the chosen game folder, the active swaps, their
//! backups, and the checks that run before anything is written.

use crate::backup::BackupStore;
use crate::detect::{self, Source};
use crate::guard::GameDir;
use crate::presets::{Preset, PresetStore, PresetSwap};
use crate::upk::crypto::KeyRing;
use crate::official;
use crate::upk::swap;
use crate::paint::Paint;
use crate::{now_ms, sha256_hex, write_atomic, Error, Item, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Id of the standard ball in swap records (not an inventory item).
pub const BALL_ID: i64 = -1;
const BALL_PACKAGE: &str = "GameInfo_Soccar";
const BALL_TEXTURE: &str = "Ball_Default00_D";

fn ball_item() -> &'static Item {
    static BALL: std::sync::OnceLock<Item> = std::sync::OnceLock::new();
    BALL.get_or_init(|| Item {
        id: BALL_ID,
        product: "Ballon".into(),
        slot: "Ball".into(),
        category: "ball".into(),
        quality: None,
        paintable: Some(false),
        asset_package: BALL_PACKAGE.into(),
        asset_path: String::new(),
        object_name: Some(BALL_TEXTURE.into()),
        object_class: Some("Texture2D".into()),
        is_multi_asset_package: None,
        compatible_body_id: None,
        compatible_body_name: None,
    })
}
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameConfig {
    pub path: PathBuf,
    pub source: Source,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SwapRecord {
    pub id: String,
    pub owned_id: i64,
    /// Same as `owned_id` when only the paint changes.
    pub target_id: i64,
    #[serde(default)]
    pub paint: Option<Paint>,
    /// Name of the user's picture, for a ball skin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<String>,
    /// Package file changed in CookedPCConsole.
    pub file: String,
    pub applied_at: u64,
    /// SHA-256 of what Wrap wrote. If the file no longer has it, something
    /// else (usually a game update) replaced it.
    pub sha256_written: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    game: Option<GameConfig>,
    swaps: Vec<SwapRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SwapState {
    /// The file still holds what Wrap wrote.
    Active,
    /// The file changed since (game update, repair): the backup is stale.
    Overwritten,
    /// The file is back to the original (e.g. "verify files" in the launcher).
    Reverted,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwapView {
    pub id: String,
    pub owned: Item,
    pub target: Item,
    pub file: String,
    pub applied_at: u64,
    pub sha256: String,
    pub paint: Option<Paint>,
    pub skin: Option<String>,
    pub state: SwapState,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    pub path: Option<String>,
    pub source: Option<Source>,
    pub valid: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub game: GameInfo,
    pub game_running: bool,
    /// Files whose swap was undone or replaced outside Wrap.
    pub changed_files: Vec<String>,
    pub swaps: Vec<SwapView>,
    pub version: String,
}

pub struct Manager {
    data_dir: PathBuf,
    items: Vec<Item>,
    by_id: HashMap<i64, usize>,
    keys: Arc<KeyRing>,
    state: State,
    game: Option<GameDir>,
    backups: BackupStore,
    pub presets: PresetStore,
}

impl Manager {
    pub fn open(data_dir: impl Into<PathBuf>, items: Vec<Item>, keys: KeyRing) -> Result<Self> {
        let data_dir = data_dir.into();
        std::fs::create_dir_all(&data_dir)?;
        let state: State = match std::fs::read(data_dir.join("state.json")) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| Error::msg(format!("state.json: {e}")))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::default(),
            Err(e) => return Err(e.into()),
        };
        let by_id = items.iter().enumerate().map(|(i, it)| (it.id, i)).collect();
        let game = state.game.as_ref().and_then(|g| GameDir::open(&g.path).ok());
        let mut m = Self {
            backups: BackupStore::open(data_dir.join("backups"))?,
            presets: PresetStore::open(data_dir.join("presets.json"))?,
            data_dir,
            items,
            by_id,
            keys: Arc::new(keys),
            state,
            game,
        };
        m.drop_orphan_backups()?;
        Ok(m)
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn item(&self, id: i64) -> Result<&Item> {
        if id == BALL_ID {
            return Ok(ball_item());
        }
        self.by_id.get(&id).map(|&i| &self.items[i]).ok_or_else(|| Error::msg(format!("item {id} introuvable")))
    }

    /// What the picture reader needs, so it can run without the lock.
    pub fn thumbs(&self) -> Option<crate::thumbs::Thumbs> {
        Some(crate::thumbs::Thumbs { game: self.game.clone()?, keys: self.keys.clone(), cache_dir: self.data_dir.join("thumbs") })
    }

    pub fn backup_dir(&self) -> &Path {
        self.backups.dir()
    }

    fn save(&self) -> Result<()> {
        let json = serde_json::to_vec_pretty(&self.state).map_err(|e| Error::msg(e.to_string()))?;
        write_atomic(&self.data_dir.join("state.json"), &json)
    }

    fn game(&self) -> Result<&GameDir> {
        self.game.as_ref().ok_or(Error::NoGameDir)
    }

    // ------------------------------------------------------------ game dir --

    /// Uses the saved folder, or looks for Epic and Steam installs.
    pub fn ensure_game(&mut self) -> Result<()> {
        if self.game.is_none() {
            self.detect_game()?;
        }
        Ok(())
    }

    pub fn detect_game(&mut self) -> Result<Option<Source>> {
        match detect::detect() {
            Some((gd, src)) => self.set_game_dir(gd, src).map(|_| Some(src)),
            None => Ok(None),
        }
    }

    pub fn set_game_path(&mut self, path: &Path) -> Result<()> {
        let gd = GameDir::open(path)?;
        self.set_game_dir(gd, Source::Manual)
    }

    fn set_game_dir(&mut self, gd: GameDir, source: Source) -> Result<()> {
        if let Some(cur) = &self.game {
            if cur != &gd && !self.state.swaps.is_empty() {
                return Err(Error::msg("Des swaps sont actifs sur l'autre dossier du jeu. Restaure-les avant d'en changer."));
            }
        }
        self.state.game = Some(GameConfig { path: gd.root().to_path_buf(), source });
        self.game = Some(gd);
        self.save()
    }

    // -------------------------------------------------------------- status --

    fn file_state(&self, rec: &SwapRecord) -> SwapState {
        let Ok(game) = self.game() else { return SwapState::Overwritten };
        let Ok(bytes) = game.read_file(&rec.file) else { return SwapState::Overwritten };
        let hash = sha256_hex(&bytes);
        if hash == rec.sha256_written {
            SwapState::Active
        } else if self.backups.entry(&rec.file).is_some_and(|e| e.sha256 == hash) {
            SwapState::Reverted
        } else {
            SwapState::Overwritten
        }
    }

    pub fn status(&self, game_running: bool) -> Status {
        let swaps: Vec<SwapView> = self
            .state
            .swaps
            .iter()
            .filter_map(|r| {
                Some(SwapView {
                    id: r.id.clone(),
                    owned: self.item(r.owned_id).ok()?.clone(),
                    target: self.item(r.target_id).ok()?.clone(),
                    file: r.file.clone(),
                    applied_at: r.applied_at,
                    sha256: r.sha256_written.clone(),
                    paint: r.paint.clone(),
                    skin: r.skin.clone(),
                    state: self.file_state(r),
                })
            })
            .collect();
        let changed_files = swaps.iter().filter(|s| s.state != SwapState::Active).map(|s| s.file.clone()).collect();
        Status {
            game: GameInfo {
                path: self.game.as_ref().map(|g| g.root().display().to_string()),
                source: self.game.as_ref().and(self.state.game.as_ref().map(|g| g.source)),
                valid: self.game.is_some(),
            },
            game_running,
            changed_files,
            swaps,
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    // --------------------------------------------------------------- swaps --

    /// Swaps the look of `owned_id` for `target_id`.
    pub fn apply_swap(&mut self, owned_id: i64, target_id: i64, game_running: bool) -> Result<SwapRecord> {
        self.apply(owned_id, Some(target_id), None, game_running)
    }

    /// Changes how `owned_id` looks: shows `target_id` in its place, recolours
    /// it with `paint`, or both (the target's content gets the paint).
    /// `game_running` comes from the caller so the rule can be tested
    /// without a real game.
    pub fn apply(&mut self, owned_id: i64, target_id: Option<i64>, paint: Option<Paint>, game_running: bool) -> Result<SwapRecord> {
        if game_running {
            return Err(Error::GameRunning);
        }
        let owned = self.item(owned_id)?.clone();
        let target = match target_id {
            Some(t) if t != owned_id => Some(self.item(t)?.clone()),
            Some(_) if paint.is_none() => return Err(Error::msg("Choisis deux items différents.")),
            _ => None,
        };
        if target.is_none() && paint.is_none() {
            return Err(Error::msg("Choisis un item à voir à la place, ou une peinture."));
        }
        if owned.category == crate::PAINT_ONLY && target.is_some() {
            return Err(Error::msg("Wrap peint les voitures, mais ne les remplace pas par une autre."));
        }
        if owned.category != crate::PAINT_ONLY && !crate::COSMETIC_CATEGORIES.contains(&owned.category.as_str()) {
            return Err(Error::msg("Wrap ne sait pas modifier cette catégorie d'items."));
        }
        if let Some(t) = &target {
            if owned.category != t.category {
                return Err(Error::msg("Les deux items doivent être de la même catégorie."));
            }
        }
        let game = self.game()?.clone();
        let owned_file = game
            .find_package(&owned.asset_package)
            .ok_or_else(|| Error::msg(format!("Fichier de « {} » introuvable dans le jeu ({}).", owned.product, owned.asset_package)))?;
        let donor_file = match &target {
            Some(t) => Some(
                game.find_package(&t.asset_package)
                    .ok_or_else(|| Error::msg(format!("Fichier de « {} » introuvable dans le jeu ({}).", t.product, t.asset_package)))?,
            ),
            None => None,
        };
        if let (Some(t), Some(df)) = (&target, &donor_file) {
            if owned_file.eq_ignore_ascii_case(df) && owned.object_name == t.object_name {
                return Err(Error::msg("Ces deux items utilisent déjà le même fichier."));
            }
        }

        // One package, one change: refuse to stack a second item onto a file
        // another swap already changed, or to build on a stale file.
        if let Some(other) = self.state.swaps.iter().find(|r| r.file == owned_file) {
            if other.owned_id != owned_id {
                let name = self.item(other.owned_id).map(|i| i.product.clone()).unwrap_or_default();
                return Err(Error::msg(format!("Le swap de « {name} » modifie déjà {owned_file}. Annule-le d'abord.")));
            }
            if self.file_state(other) == SwapState::Overwritten {
                return Err(Error::msg("Le jeu a remplacé ce fichier (mise à jour ?). Nettoie les swaps signalés avant de recommencer."));
            }
        }

        let fresh_backup = self.backups.entry(&owned_file).is_none();
        self.backups.ensure(&game, &owned_file)?;
        let built = self.build_output(&game, &owned, target.as_ref(), donor_file.as_deref(), &owned_file, paint.as_ref());
        let out = match built {
            Ok(out) => out,
            Err(e) => {
                // Nothing was written: drop a backup made only for this try.
                if fresh_backup {
                    let _ = self.backups.forget(&owned_file);
                }
                return Err(e);
            }
        };
        self.write_swap(&game, owned_id, target.as_ref().map_or(owned_id, |t| t.id), paint, None, owned_file, &out)
    }

    fn build_output(&self, game: &GameDir, owned: &Item, target: Option<&Item>, donor_file: Option<&str>, owned_file: &str, paint: Option<&Paint>) -> Result<Vec<u8>> {
        let owned_bytes = self.backups.original(owned_file)?;
        // Paint first, while the package still has its own names.
        let painted = |bytes: Vec<u8>, file: &str, item: &Item| match paint {
            Some(p) => self.paint(&bytes, file, item, p),
            None => Ok(bytes),
        };
        // The game paints the item with the owned item's inventory paint
        // (a Lunation in Orange would turn its Affluenter orange): cut that
        // link so the game shows exactly what Wrap built.
        let detach = |bytes: Vec<u8>| official::detach_inventory_paint(&bytes, owned_file, &self.keys);
        let (Some(t), Some(df)) = (target, donor_file) else { return detach(painted(owned_bytes, owned_file, owned)?) };
        // If the donor's own file is swapped, read its original.
        let donor_bytes = match self.backups.entry(df) {
            Some(_) => self.backups.original(df)?,
            None => game.read_file(df)?,
        };
        let donor_bytes = painted(donor_bytes, df, t)?;
        let engine_guid = game.read_file("Engine.upk").ok().and_then(|b| swap::package_guid(&b));
        let pairs = swap::infer_name_pairs(&owned.asset_ref(), &t.asset_ref());
        detach(swap::build_swapped_package(&donor_bytes, df, &owned_bytes, owned_file, &pairs, &self.keys, engine_guid)?)
    }

    /// The game's own painted look when the item has one, otherwise a plain
    /// recolour of the colours stored in its package.
    fn paint(&self, bytes: &[u8], file: &str, item: &Item, paint: &Paint) -> Result<Vec<u8>> {
        let object = item.object_name.as_deref().unwrap_or(&item.asset_package);
        let source = crate::official::by_name(&paint.name).map_or(crate::official::Source::Custom(paint.rgb), crate::official::Source::Official);
        let official = crate::official::paint_package(bytes, file, object, &self.keys, source);
        if item.category == crate::PAINT_ONLY {
            return official; // a plain recolour would only touch its effects
        }
        official.or_else(|_| crate::paint::recolor_package(bytes, file, &self.keys, paint.rgb).map(|r| r.0))
    }

    /// Records the change first, then writes. A crash in between leaves a
    /// record whose file is still original, which status reports as reverted.
    fn write_swap(&mut self, game: &GameDir, owned_id: i64, target_id: i64, paint: Option<Paint>, skin: Option<String>, file: String, data: &[u8]) -> Result<SwapRecord> {
        let rec = SwapRecord {
            id: format!("{owned_id}-{}", now_ms()),
            owned_id,
            target_id,
            paint,
            skin,
            file: file.clone(),
            applied_at: now_ms(),
            sha256_written: sha256_hex(data),
        };
        self.state.swaps.retain(|r| r.file != file);
        self.state.swaps.insert(0, rec.clone());
        self.save()?;
        game.write_file(&file, data)?;
        if sha256_hex(&game.read_file(&file)?) != rec.sha256_written {
            return Err(Error::msg(format!("{file}: le fichier écrit ne correspond pas à ce qui était prévu")));
        }
        Ok(rec)
    }

    /// Puts the user's picture (`png`, laid out like the standard ball's
    /// colour texture) on the standard ball. Shown only on this PC.
    pub fn apply_ball_skin(&mut self, png: &[u8], name: &str, game_running: bool) -> Result<SwapRecord> {
        if game_running {
            return Err(Error::GameRunning);
        }
        let img = crate::texture::read_png(png)?;
        let game = self.game()?.clone();
        let file = game.find_package(BALL_PACKAGE).ok_or_else(|| Error::msg(format!("Fichier du ballon introuvable dans le jeu ({BALL_PACKAGE}).")))?;
        if let Some(other) = self.state.swaps.iter().find(|r| r.file == file) {
            if self.file_state(other) == SwapState::Overwritten {
                return Err(Error::msg("Le jeu a remplacé ce fichier (mise à jour ?). Nettoie les swaps signalés avant de recommencer."));
            }
        }
        let fresh_backup = self.backups.entry(&file).is_none();
        self.backups.ensure(&game, &file)?;
        let built = self.backups.original(&file).and_then(|orig| crate::texture::replace_texture(&orig, &file, BALL_TEXTURE, &img, &self.keys));
        let out = match built {
            Ok(out) => out,
            Err(e) => {
                if fresh_backup {
                    let _ = self.backups.forget(&file);
                }
                return Err(e);
            }
        };
        let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
        self.write_swap(&game, BALL_ID, BALL_ID, None, Some(name), file, &out)
    }

    /// Undoes one swap. A file the game already replaced is left alone: the
    /// old backup would downgrade it.
    pub fn revert_swap(&mut self, id: &str, game_running: bool) -> Result<()> {
        if game_running {
            return Err(Error::GameRunning);
        }
        let rec = self.state.swaps.iter().find(|r| r.id == id).cloned().ok_or_else(|| Error::msg("swap introuvable"))?;
        match self.file_state(&rec) {
            SwapState::Active => {
                let game = self.game()?.clone();
                self.backups.restore(&game, &rec.file)?;
            }
            SwapState::Overwritten | SwapState::Reverted => self.backups.forget(&rec.file)?,
        }
        self.state.swaps.retain(|r| r.id != id);
        self.save()
    }

    /// Restores every file. Returns how many swaps were undone.
    pub fn restore_all(&mut self, game_running: bool) -> Result<usize> {
        if game_running {
            return Err(Error::GameRunning);
        }
        let ids: Vec<String> = self.state.swaps.iter().map(|r| r.id.clone()).collect();
        let mut errors = Vec::new();
        for id in &ids {
            if let Err(e) = self.revert_swap(id, false) {
                errors.push(e.to_string());
            }
        }
        if errors.is_empty() {
            Ok(ids.len())
        } else {
            Err(Error::msg(format!("{} fichier(s) non restauré(s) : {}", errors.len(), errors.join(" ; "))))
        }
    }

    /// Forgets swaps whose file was replaced or reverted outside Wrap.
    /// Writes nothing to the game.
    pub fn dismiss_changes(&mut self) -> Result<usize> {
        let stale: Vec<SwapRecord> = self.state.swaps.iter().filter(|r| self.file_state(r) != SwapState::Active).cloned().collect();
        for r in &stale {
            self.backups.forget(&r.file)?;
        }
        self.state.swaps.retain(|r| !stale.contains(r));
        self.save()?;
        Ok(stale.len())
    }

    /// Backups left without a swap (crash before the record was saved) whose
    /// game file is still the original are useless: drop them.
    fn drop_orphan_backups(&mut self) -> Result<()> {
        let Some(game) = self.game.clone() else { return Ok(()) };
        for name in self.backups.names() {
            if self.state.swaps.iter().any(|r| r.file == name) {
                continue;
            }
            let same = game.read_file(&name).ok().map(|b| sha256_hex(&b)) == self.backups.entry(&name).map(|e| e.sha256.clone());
            if same {
                self.backups.forget(&name)?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------- presets --

    pub fn save_preset(&mut self, name: &str) -> Result<Preset> {
        let swaps = self.state.swaps.iter().filter(|r| r.skin.is_none()).map(|r| PresetSwap { owned_id: r.owned_id, target_id: r.target_id, paint: r.paint.clone() }).collect();
        self.presets.add(name, swaps)
    }

    /// Applies each swap of a preset; returns how many worked and the errors.
    pub fn apply_preset(&mut self, id: &str, game_running: bool) -> Result<(usize, Vec<String>)> {
        if game_running {
            return Err(Error::GameRunning);
        }
        let preset = self.presets.get(id).cloned().ok_or_else(|| Error::msg("preset introuvable"))?;
        let mut ok = 0;
        let mut errors = Vec::new();
        for s in &preset.swaps {
            match self.apply(s.owned_id, Some(s.target_id), s.paint.clone(), false) {
                Ok(_) => ok += 1,
                Err(e) => errors.push(e.to_string()),
            }
        }
        Ok((ok, errors))
    }

    pub fn import_preset(&mut self, json: &str) -> Result<Preset> {
        let p = crate::presets::parse_export(json)?;
        for s in &p.swaps {
            let (a, b) = (self.item(s.owned_id)?, self.item(s.target_id)?);
            if a.category != b.category {
                return Err(Error::msg(format!("preset invalide : « {} » et « {} » ne sont pas de la même catégorie", a.product, b.product)));
            }
        }
        self.presets.add(&p.name, p.swaps)
    }

    pub fn export_preset(&self, id: &str) -> Result<String> {
        let p = self.presets.get(id).ok_or_else(|| Error::msg("preset introuvable"))?;
        crate::presets::to_export(p, |i| self.item(i).ok().map(|it| it.product.clone()))
    }
}
