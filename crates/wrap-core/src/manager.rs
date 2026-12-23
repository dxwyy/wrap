// Wrap — GPL-3.0-only.
//! Ties it all together: the chosen game folder, the active swaps, their
//! backups, and the checks that run before anything is written.

use crate::backup::BackupStore;
use crate::decal::CustomDecal;
use crate::detect::{self, Source};
use crate::guard::GameDir;
use crate::presets::{Preset, PresetStore, PresetSwap};
use crate::upk::crypto::KeyRing;
use crate::official;
use crate::thumbs::Image;
use crate::upk::edit::copy_objects;
use crate::upk::package::Package;
use crate::upk::parser;
use crate::upk::swap;
use crate::paint::Paint;
use crate::{load_saved, now_ms, save_json, sha256_hex, title, write_atomic, Error, Item, Result};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// Id of the standard ball in swap records (not an inventory item).
pub const BALL_ID: i64 = -1;
const BALL_PACKAGE: &str = "GameInfo_Soccar";
const BALL_TEXTURE: &str = "Ball_Default00_D";
const BALL_MESH: &str = "Ball_DefaultBall00";

/// Id of the player title in swap records, and the id its records share:
/// one title is spread over the files of [`title::PACKAGES`].
pub const TITLE_ID: i64 = -2;
const TITLE_SWAP: &str = "title";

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

/// Id of the boost gauge's background in swap records.
pub const GAUGE_ID: i64 = -3;
const GAUGE_PACKAGE: &str = "GFX_Hud";
const GAUGE_TEXTURE: &str = "BoostMeter_Background";
const GAUGE_BAR: &str = "BoostMeter_Fill";

/// Class of the objects a title or a picture changes.
fn changed_class(id: i64) -> &'static str {
    if id == TITLE_ID { "SwfMovie" } else { "Texture2D" }
}

fn gauge_item() -> &'static Item {
    static GAUGE: std::sync::OnceLock<Item> = std::sync::OnceLock::new();
    GAUGE.get_or_init(|| Item { id: GAUGE_ID, product: "Jauge de boost".into(), slot: "Gauge".into(), category: "gauge".into(), ..ball_item().clone() })
}

fn title_item() -> &'static Item {
    static TITLE: std::sync::OnceLock<Item> = std::sync::OnceLock::new();
    TITLE.get_or_init(|| Item { id: TITLE_ID, product: "Titre".into(), slot: "Title".into(), category: "title".into(), ..ball_item().clone() })
}
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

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
    /// Name of the user's picture for a ball skin, or the two titles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<String>,
    /// Package file changed in CookedPCConsole.
    pub file: String,
    pub applied_at: u64,
    /// SHA-256 of what Wrap wrote. If the file no longer has it, something
    /// else (usually a game update) replaced it.
    pub sha256_written: String,
    /// Made since 0.6.2, which puts the item where the game looks for it
    /// (missing in older records).
    #[serde(default)]
    pub placed: bool,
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
    /// Made by an old version whose files were slightly damaged: redo it.
    pub outdated: bool,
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
    /// Hashes by file, with the date and size they were computed for.
    hashes: RefCell<HashMap<String, (SystemTime, u64, String)>>,
    pub presets: PresetStore,
}

impl Manager {
    pub fn open(data_dir: impl Into<PathBuf>, items: Vec<Item>, keys: KeyRing) -> Result<Self> {
        let data_dir = data_dir.into();
        std::fs::create_dir_all(&data_dir)?;
        let state: State = load_saved(&data_dir.join("state.json")).unwrap_or_default();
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
            hashes: RefCell::default(),
        };
        if let Some(game) = &m.game {
            game.remove_leftovers();
        }
        let _ = m.drop_orphan_backups(); // tidying up must not stop Wrap
        Ok(m)
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn item(&self, id: i64) -> Result<&Item> {
        if id == BALL_ID {
            return Ok(ball_item());
        }
        if id == TITLE_ID {
            return Ok(title_item());
        }
        if id == GAUGE_ID {
            return Ok(gauge_item());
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
        save_json(&self.data_dir.join("state.json"), &self.state)
    }

    fn game(&self) -> Result<&GameDir> {
        self.game.as_ref().ok_or(Error::NoGameDir)
    }

    // ------------------------------------------------------------ game dir --

    /// Uses the saved folder, or looks for Epic and Steam installs. With swaps
    /// in a folder that is not there (unplugged drive), the user decides.
    pub fn ensure_game(&mut self) -> Result<()> {
        if self.game.is_none() && self.state.swaps.is_empty() {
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

    /// An error means "not known now" (unplugged drive, locked file). It must
    /// never count as a game update: the backup would be thrown away.
    fn file_state(&self, rec: &SwapRecord) -> Result<SwapState> {
        let game = self.game()?;
        match game.hash_file(&rec.file) {
            Ok(hash) => Ok(self.state_for(rec, &hash)),
            Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound && game.present() => Ok(SwapState::Overwritten),
            Err(e) => Err(e),
        }
    }

    /// Same, but reads a file again only when its date or size changed:
    /// status is asked every few seconds, and some files weigh 50 MB.
    fn file_state_seen(&self, rec: &SwapRecord) -> Result<SwapState> {
        let game = self.game()?;
        let Some((date, size)) = std::fs::metadata(game.root().join(&rec.file)).ok().and_then(|m| Some((m.modified().ok()?, m.len()))) else {
            return self.file_state(rec);
        };
        if let Some((d, s, hash)) = self.hashes.borrow().get(&rec.file) {
            if (*d, *s) == (date, size) {
                return Ok(self.state_for(rec, hash));
            }
        }
        let hash = game.hash_file(&rec.file)?;
        let state = self.state_for(rec, &hash);
        self.hashes.borrow_mut().insert(rec.file.clone(), (date, size, hash));
        Ok(state)
    }

    /// Files Wrap 0.2 to 0.6.1 rebuilt with a header the game refuses.
    fn refused_by_game(&self, file: &str) -> bool {
        use std::io::Read;
        let mut head = Vec::new();
        let read = self.game().ok().and_then(|g| std::fs::File::open(g.root().join(file)).ok()).and_then(|f| f.take(1 << 16).read_to_end(&mut head).ok());
        read.is_some() && parser::parse_prefix(&head).is_ok_and(|(s, m)| m.last_block_size != parser::last_block(s.total_header_size, s.name_offset))
    }

    fn state_for(&self, rec: &SwapRecord, hash: &str) -> SwapState {
        if hash == rec.sha256_written {
            SwapState::Active
        } else if self.backups.entry(&rec.file).is_some_and(|e| e.sha256 == hash) {
            SwapState::Reverted
        } else {
            SwapState::Overwritten
        }
    }

    pub fn status(&self, game_running: bool) -> Status {
        let mut swaps: Vec<SwapView> = self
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
                    state: self.file_state_seen(r).unwrap_or(SwapState::Active), // nothing says it changed
                    outdated: (!r.placed && r.owned_id >= 0 && r.skin.is_none() && r.owned_id != r.target_id) || self.refused_by_game(&r.file),
                })
            })
            .collect();
        let changed_files = swaps.iter().filter(|s| s.state != SwapState::Active).map(|s| s.file.clone()).collect();
        // A title is one swap over many files: show it once, as changed when
        // any of its files is.
        let changed: HashMap<String, SwapState> = swaps.iter().filter(|s| s.state != SwapState::Active).map(|s| (s.id.clone(), s.state)).collect();
        let mut seen = HashSet::new();
        swaps.retain(|s| seen.insert(s.id.clone()));
        for s in &mut swaps {
            s.state = changed.get(&s.id).copied().unwrap_or(s.state);
        }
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
        self.apply_item(owned_id, target_id, paint, None, game_running)
    }

    /// Shows a custom decal in place of the decal `owned_id`, which must be
    /// one of the same car. Shown only on this PC.
    pub fn apply_decal(&mut self, owned_id: i64, decal: &CustomDecal, game_running: bool) -> Result<SwapRecord> {
        let owned = self.item(owned_id)?;
        if owned.category != "decal" || owned.compatible_body_id != Some(decal.body_id) {
            return Err(Error::msg("Choisis un décal de la même voiture que le tien."));
        }
        if self.item(decal.skin_id).is_err() {
            return Err(Error::msg(format!("Ce décal s'appuie sur un décal du jeu que Wrap ne connaît pas (n° {}).", decal.skin_id)));
        }
        let rec = self.apply_item(owned_id, Some(decal.skin_id), None, Some(decal), game_running)?;
        decal.save(&self.decal_copy(owned_id))?;
        Ok(rec)
    }

    fn decal_copy(&self, owned_id: i64) -> PathBuf {
        self.data_dir.join("pictures").join(format!("decal-{owned_id}"))
    }

    /// The shape of a car, to show a decal on it.
    pub fn car(&self, body_id: i64) -> Result<crate::mesh::Mesh> {
        let game = self.game()?;
        let missing = || Error::msg("Voiture introuvable dans le jeu.");
        let file = game.find_package(&self.item(body_id)?.asset_package).ok_or_else(missing)?;
        crate::mesh::car(&Package::open(&game.read_file(&file)?, &file, &self.keys)?).ok_or_else(missing)
    }

    fn apply_item(&mut self, owned_id: i64, target_id: Option<i64>, paint: Option<Paint>, decal: Option<&CustomDecal>, game_running: bool) -> Result<SwapRecord> {
        if game_running {
            return Err(Error::GameRunning);
        }
        let owned = self.item(owned_id)?.clone();
        let target = match target_id {
            Some(t) if t != owned_id => Some(self.item(t)?.clone()),
            Some(_) if paint.is_none() && decal.is_none() => return Err(Error::msg("Choisis deux items différents.")),
            _ => None,
        };
        if target.is_none() && paint.is_none() && decal.is_none() {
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
            self.refuse_replaced(|r| r.file == owned_file)?;
        }

        let fresh_backup = self.backups.entry(&owned_file).is_none();
        self.backups.ensure(&game, &owned_file)?;
        let built = self.build_output(&game, &owned, target.as_ref(), donor_file.as_deref(), &owned_file, paint.as_ref(), decal);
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
        self.write_swap(&game, owned_id, target.as_ref().map_or(owned_id, |t| t.id), paint, decal.map(|d| d.name.clone()), owned_file, &out)
    }

    #[allow(clippy::too_many_arguments)]
    fn build_output(&self, game: &GameDir, owned: &Item, target: Option<&Item>, donor_file: Option<&str>, owned_file: &str, paint: Option<&Paint>, decal: Option<&CustomDecal>) -> Result<Vec<u8>> {
        let owned_bytes = self.backups.original(owned_file)?;
        // Paint or pictures first, while the package still has its own names.
        let painted = |bytes: Vec<u8>, file: &str, item: &Item| match (decal, paint) {
            (Some(d), _) => d.apply(&bytes, file, item.object_name.as_deref().unwrap_or(&item.asset_package), &self.keys),
            (None, Some(p)) => self.paint(&bytes, file, item, p),
            (None, None) => Ok(bytes),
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
        let asset = official::find_asset(&donor_bytes, df, &t.asset_ref(), &self.keys);
        let mut out = swap::build_swapped_package(&donor_bytes, df, &owned_bytes, owned_file, &pairs, &self.keys, engine_guid)?;
        if let Some(asset) = asset {
            out = official::put_in_place(out, owned_file, asset, &owned.asset_path, &self.keys)?;
        }
        detach(out)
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

    /// Nothing is built on a file the game replaced: its backup is outdated.
    fn refuse_replaced(&self, concerned: impl Fn(&SwapRecord) -> bool) -> Result<()> {
        for r in self.state.swaps.iter().filter(|r| concerned(r)) {
            if self.file_state(r)? == SwapState::Overwritten {
                return Err(Error::msg("Le jeu a remplacé ce fichier (mise à jour ?). Nettoie les swaps signalés avant de recommencer."));
            }
        }
        Ok(())
    }

    /// Writes a file and makes `swaps` the list, whose records of that file
    /// all describe `data`. The list is saved just before the file changes and
    /// put back when it does not: a record that lies costs the backup.
    fn write_recorded(&mut self, game: &GameDir, file: &str, data: &[u8], swaps: Vec<SwapRecord>) -> Result<()> {
        let before = std::mem::replace(&mut self.state.swaps, swaps);
        let hash = sha256_hex(data);
        for r in self.state.swaps.iter_mut().filter(|r| r.file == file) {
            r.sha256_written = hash.clone();
        }
        let done = game.write_file(file, data, || self.save());
        if done.is_err() {
            self.state.swaps = before;
            let _ = self.save();
            let _ = self.drop_orphan_backups();
        }
        done
    }

    fn write_swap(&mut self, game: &GameDir, owned_id: i64, target_id: i64, paint: Option<Paint>, skin: Option<String>, file: String, data: &[u8]) -> Result<SwapRecord> {
        let rec = SwapRecord {
            id: if owned_id == TITLE_ID { TITLE_SWAP.into() } else { format!("{owned_id}-{}", now_ms()) },
            owned_id,
            target_id,
            paint,
            skin,
            file: file.clone(),
            applied_at: now_ms(),
            sha256_written: sha256_hex(data),
            placed: true,
        };
        let mut swaps = self.state.swaps.clone();
        swaps.retain(|r| r.file != file || r.owned_id != owned_id);
        swaps.insert(0, rec.clone());
        self.write_recorded(game, &file, data, swaps)?;
        if sha256_hex(&game.read_file(&file)?) != rec.sha256_written {
            return Err(Error::msg(format!("{file}: le fichier écrit ne correspond pas à ce qui était prévu")));
        }
        Ok(rec)
    }

    /// Puts the user's picture (`png`, laid out like the standard ball's
    /// colour texture) on the standard ball. Shown only on this PC.
    pub fn apply_ball_skin(&mut self, png: &[u8], name: &str, game_running: bool) -> Result<SwapRecord> {
        let img = crate::texture::read_png(png)?;
        let rec = self.apply_pictures(BALL_ID, BALL_PACKAGE, name, None, game_running, |_| Ok(vec![(BALL_TEXTURE, img)]))?;
        self.keep_picture(BALL_ID, png)?;
        Ok(rec)
    }

    /// Boost gauge: a logo behind the number (`png`; `None` leaves the one in
    /// place) and the colour of the bar (`None` for the game's). Shown only
    /// on this PC.
    pub fn apply_gauge(&mut self, png: Option<&[u8]>, name: &str, color: Option<[u8; 3]>, game_running: bool) -> Result<SwapRecord> {
        let logo = png.map(crate::texture::read_png).transpose()?;
        let current = self.state.swaps.iter().find(|r| r.owned_id == GAUGE_ID).and_then(|r| r.skin.clone()).unwrap_or_default();
        let name = if logo.is_some() { name.to_string() } else { current };
        let paint = color.map(|rgb| Paint { name: "Custom".into(), rgb });
        let rec = self.apply_pictures(GAUGE_ID, GAUGE_PACKAGE, &name, paint, game_running, |original| {
            let bar = original(GAUGE_BAR)?;
            let mut out = vec![(GAUGE_BAR, color.map_or(bar.clone(), |c| crate::texture::recolor_bar(&bar, c)))];
            if let Some(logo) = &logo {
                out.push((GAUGE_TEXTURE, crate::texture::gauge_background(&original(GAUGE_TEXTURE)?, logo)));
            }
            Ok(out)
        })?;
        if let Some(png) = png {
            self.keep_picture(GAUGE_ID, png)?;
        }
        Ok(rec)
    }

    /// The user's own picture, kept to put it back after a game update.
    fn picture_path(&self, id: i64) -> PathBuf {
        self.data_dir.join("pictures").join(if id == BALL_ID { "ball.png" } else { "gauge.png" })
    }

    fn keep_picture(&self, id: i64, png: &[u8]) -> Result<()> {
        write_atomic(&self.picture_path(id), png)
    }

    /// The ball as the game shows it now: its shape and its picture.
    pub fn ball(&self) -> Result<(crate::mesh::Mesh, Vec<u8>)> {
        let game = self.game()?;
        let file = game.find_package(BALL_PACKAGE).ok_or_else(|| Error::msg("Fichier du ballon introuvable dans le jeu."))?;
        let bytes = game.read_file(&file)?;
        let pkg = Package::open(&bytes, &file, &self.keys)?;
        let mesh = crate::mesh::static_mesh(&pkg, BALL_MESH).ok_or_else(|| Error::msg("Forme du ballon non reconnue."))?;
        let e = pkg.exports.iter().find(|e| pkg.class_of(e) == "Texture2D" && pkg.name(e.name) == BALL_TEXTURE);
        let img = e.and_then(|e| crate::thumbs::texture_image(&pkg, e, 1024)).ok_or_else(|| Error::msg("Texture du ballon introuvable."))?;
        Ok((mesh, crate::thumbs::encode_png(&img)?))
    }

    /// The boost gauge's background as the game shows it now, as a PNG.
    pub fn gauge_picture(&self) -> Result<Vec<u8>> {
        let game = self.game()?;
        let file = game.find_package(GAUGE_PACKAGE).ok_or_else(|| Error::msg("Fichier de la jauge introuvable dans le jeu."))?;
        crate::thumbs::encode_png(&self.read_texture(&game.read_file(&file)?, &file, GAUGE_TEXTURE)?)
    }

    fn read_texture(&self, bytes: &[u8], file: &str, texture: &str) -> Result<Image> {
        let pkg = Package::open(bytes, file, &self.keys)?;
        let found = pkg.exports.iter().find(|e| pkg.class_of(e) == "Texture2D" && pkg.name(e.name) == texture);
        found.and_then(|e| crate::thumbs::texture_image(&pkg, e, u32::MAX)).ok_or_else(|| Error::msg(format!("Texture {texture} introuvable dans {file}.")))
    }

    /// Replaces textures of a package with what `draw` makes of the original
    /// ones, which it reads by name. Other changes to the file stay.
    fn apply_pictures(
        &mut self,
        id: i64,
        package: &str,
        name: &str,
        paint: Option<Paint>,
        game_running: bool,
        draw: impl FnOnce(&dyn Fn(&str) -> Result<Image>) -> Result<Vec<(&'static str, Image)>>,
    ) -> Result<SwapRecord> {
        if game_running {
            return Err(Error::GameRunning);
        }
        let game = self.game()?.clone();
        let file = game.find_package(package).ok_or_else(|| Error::msg(format!("Fichier introuvable dans le jeu ({package}).")))?;
        self.refuse_replaced(|r| r.file == file)?;
        let fresh_backup = self.backups.entry(&file).is_none();
        self.backups.ensure(&game, &file)?;
        let built = self.backups.original(&file).and_then(|original| {
            let mut out = game.read_file(&file)?;
            for (texture, img) in draw(&|texture| self.read_texture(&original, &file, texture))? {
                out = crate::texture::replace_texture(&out, &file, texture, &img, &self.keys)?;
            }
            Ok(out)
        });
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
        self.write_swap(&game, id, id, paint, Some(name), file, &out)
    }

    /// The title and the boost gauge both change the HUD's file, one its
    /// movies and the other its textures. `out` is that file with only the
    /// title: adds the gauge when it is active.
    fn keep_gauge(&self, game: &GameDir, file: &str, out: Vec<u8>) -> Result<Vec<u8>> {
        if !self.state.swaps.iter().any(|r| r.file == file && r.owned_id != TITLE_ID) {
            return Ok(out);
        }
        Ok(copy_objects(&out, &game.read_file(file)?, changed_class(GAUGE_ID), &self.keys.all)?)
    }

    /// Shows `custom` in place of the player title `owned`, in every menu of
    /// the game, with a neon glow in `color`. All files change, or none.
    /// Shown only on this PC.
    pub fn apply_title(&mut self, owned: &str, custom: &str, color: [u8; 3], game_running: bool) -> Result<()> {
        if game_running {
            return Err(Error::GameRunning);
        }
        let title = title::Title { owned: title::clean(owned)?, custom: title::clean(custom)?, color };
        let game = self.game()?.clone();
        self.refuse_replaced(|r| [TITLE_ID, GAUGE_ID].contains(&r.owned_id))?;
        // Build everything before the first write.
        let mut built = Vec::new();
        for package in title::PACKAGES {
            let file = game.find_package(package).ok_or_else(|| Error::msg(format!("Fichier d'interface introuvable dans le jeu ({package}).")))?;
            let original = match self.backups.entry(&file) {
                Some(_) => self.backups.original(&file)?,
                None => game.read_file(&file)?,
            };
            if let Some(out) = title::retitle_package(original, &file, &self.keys, &title)? {
                let out = self.keep_gauge(&game, &file, out)?;
                built.push((file, out));
            }
        }
        if built.is_empty() {
            return Err(Error::msg("Aucun titre trouvé dans l'interface du jeu."));
        }
        let label = format!("{} → {}", title.owned, title.custom);
        let neon = Paint { name: "Custom".into(), rgb: color };
        for (file, out) in built {
            let done = self.backups.ensure(&game, &file).and_then(|_| self.write_swap(&game, TITLE_ID, TITLE_ID, Some(neon.clone()), Some(label.clone()), file, &out));
            if let Err(e) = done {
                if !self.state.swaps.iter().any(|r| r.id == TITLE_SWAP) {
                    return Err(e); // nothing written yet
                }
                return Err(match self.revert_swap(TITLE_SWAP, false) {
                    Ok(()) => e,
                    Err(undo) => Error::msg(format!("{e} Certains fichiers n'ont pas pu être remis : {undo}")),
                });
            }
        }
        Ok(())
    }

    /// Undoes one swap. A file the game already replaced is left alone: the
    /// old backup would downgrade it.
    pub fn revert_swap(&mut self, id: &str, game_running: bool) -> Result<()> {
        if game_running {
            return Err(Error::GameRunning);
        }
        let recs: Vec<SwapRecord> = self.state.swaps.iter().filter(|r| r.id == id).cloned().collect();
        if recs.is_empty() {
            return Err(Error::msg("swap introuvable"));
        }
        for rec in recs {
            match self.file_state(&rec)? {
                SwapState::Active => {
                    let game = self.game()?.clone();
                    if let Some(other) = self.state.swaps.iter().find(|r| r.file == rec.file && r.owned_id != rec.owned_id) {
                        // The original again, with only the other change.
                        let original = self.backups.original(&rec.file)?;
                        let out = copy_objects(&original, &game.read_file(&rec.file)?, changed_class(other.owned_id), &self.keys.all)?;
                        let mut swaps = self.state.swaps.clone();
                        swaps.retain(|r| r.file != rec.file || r.owned_id != rec.owned_id);
                        self.write_recorded(&game, &rec.file, &out, swaps)?;
                    } else {
                        self.backups.restore(&game, &rec.file)?;
                    }
                }
                SwapState::Overwritten | SwapState::Reverted => self.backups.forget(&rec.file)?,
            }
            self.state.swaps.retain(|r| r.file != rec.file || r.owned_id != rec.owned_id);
            self.save()?;
        }
        Ok(())
    }

    /// Restores every file. Returns how many swaps were undone.
    pub fn restore_all(&mut self, game_running: bool) -> Result<usize> {
        if game_running {
            return Err(Error::GameRunning);
        }
        let mut ids: Vec<String> = self.state.swaps.iter().map(|r| r.id.clone()).collect();
        let mut seen = HashSet::new();
        ids.retain(|id| seen.insert(id.clone()));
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

    /// Makes every swap again from the game's present files: after a game
    /// update, or to renew files written by an older Wrap. Returns how many
    /// worked, and what failed.
    pub fn redo_swaps(&mut self, game_running: bool) -> Result<(usize, Vec<String>)> {
        self.game()?;
        let mut seen = HashSet::new();
        let todo: Vec<SwapRecord> = self.state.swaps.iter().rev().filter(|r| seen.insert(r.id.clone())).cloned().collect();
        if todo.iter().any(|r| r.owned_id == TITLE_ID) && game_running {
            return Err(Error::GameRunning);
        }
        // The backup of a file the game replaced is from before the update.
        let before = self.state.swaps.clone();
        let mut stale = HashSet::new();
        for r in &before {
            if self.file_state(r)? == SwapState::Overwritten {
                stale.insert(r.file.clone());
            }
        }
        for file in &stale {
            self.backups.forget(file)?;
        }
        self.state.swaps.retain(|r| !stale.contains(&r.file));
        self.save()?;
        let (mut ok, mut errors) = (0, Vec::new());
        for r in todo {
            match self.redo(&r, stale.contains(&r.file)) {
                Ok(()) => ok += 1,
                Err(e) => {
                    errors.push(format!("{} : {e}", self.item(r.owned_id).map(|i| i.product.clone()).unwrap_or_default()));
                    // It stays in the list, to try again.
                    for old in before.iter().filter(|b| b.id == r.id) {
                        if !self.state.swaps.iter().any(|s| s.file == old.file && s.owned_id == old.owned_id) {
                            self.state.swaps.insert(0, old.clone());
                        }
                    }
                    self.save()?;
                }
            }
        }
        Ok((ok, errors))
    }

    fn redo(&mut self, r: &SwapRecord, stale: bool) -> Result<()> {
        let label = r.skin.clone().unwrap_or_default();
        match r.owned_id {
            TITLE_ID => {
                let (owned, custom) = label.split_once(" → ").ok_or_else(|| Error::msg("titre illisible"))?;
                self.apply_title(owned, custom, r.paint.as_ref().map_or([255; 3], |p| p.rgb), false)
            }
            BALL_ID | GAUGE_ID => {
                let png = std::fs::read(self.picture_path(r.owned_id)).ok();
                let bare = r.owned_id == GAUGE_ID && label.is_empty(); // only the bar's colour
                if png.is_none() && !bare {
                    // Applied before Wrap kept a copy of the picture.
                    return if stale { Err(Error::msg("choisis à nouveau ton image")) } else { Ok(()) };
                }
                match r.owned_id {
                    BALL_ID => self.apply_ball_skin(&png.unwrap_or_default(), &label, false)?,
                    _ => self.apply_gauge(png.as_deref().filter(|_| !bare), &label, r.paint.as_ref().map(|p| p.rgb), false)?,
                };
                Ok(())
            }
            _ if r.skin.is_some() => {
                let (decal, _) = CustomDecal::load(&self.decal_copy(r.owned_id).join("decal.json"), 0)?;
                self.apply_decal(r.owned_id, &decal, false).map(|_| ())
            }
            _ => self.apply(r.owned_id, Some(r.target_id), r.paint.clone(), false).map(|_| ()),
        }
    }

    /// Forgets swaps whose file was replaced or reverted outside Wrap.
    /// Writes nothing to the game.
    pub fn dismiss_changes(&mut self) -> Result<usize> {
        let mut stale = Vec::new();
        for r in &self.state.swaps {
            if self.file_state(r)? != SwapState::Active {
                stale.push(r.clone());
            }
        }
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
            let same = game.hash_file(&name).ok() == self.backups.entry(&name).map(|e| e.sha256.clone());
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

    pub fn preset_code(&self, id: &str) -> Result<String> {
        crate::presets::to_code(self.presets.get(id).ok_or_else(|| Error::msg("preset introuvable"))?)
    }

    pub fn export_preset(&self, id: &str) -> Result<String> {
        let p = self.presets.get(id).ok_or_else(|| Error::msg("preset introuvable"))?;
        crate::presets::to_export(p, |i| self.item(i).ok().map(|it| it.product.clone()))
    }
}
