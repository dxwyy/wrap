<h1 align="center"><img src="docs/screenshots/banner.png" alt="Wrap : tes items, ton style"></h1>

<p align="center"><b><a href="https://github.com/dxwyy/wrap/releases/latest">Télécharger pour Windows</a></b> · <b><a href="https://discord.gg/7ytyB7h2Td">Discord</a></b> · <a href="README.en.md">English</a></p>

Wrap change l'apparence de tes items cosmétiques Rocket League **sur ton PC uniquement**. Tu gardes l'item que tu possèdes, et le jeu affiche à sa place celui que tu as choisi. Les autres joueurs voient toujours ton vrai item, et ton inventaire ne change pas.

Wrap est open source, se met à jour tout seul depuis ce dépôt (c'est sa **seule connexion réseau**) et sauvegarde chaque fichier avant de le modifier.

> [!WARNING]
> Projet non affilié à Psyonix ni à Epic Games. Modifier les fichiers du jeu est contraire aux conditions d'utilisation d'Epic Games et peut entraîner une sanction sur ton compte. À utiliser à tes risques et périls. Voir [Avertissement](#avertissement).

![Catalogue avec un swap prêt : jantes OEM remplacées par des Draco roses](docs/screenshots/catalogue.png)

## Ce que fait Wrap

- **Swaps cosmétiques** : roues, boosts, goal explosions, trails, antennes, toppers, décals, bannières et bordures d'avatar. Les voitures peuvent être peintes, mais pas remplacées par une autre.
- **Versions peintes** : la version peinte officielle de chaque item est dans la liste, comme un item à part (la traînée Classic en noir, une jante en Blanc titane…). Wrap applique les règles et les couleurs que le jeu a prévues pour cet item. Une couleur libre est aussi possible, et les items sans version peinte, comme l'Alpha Boost, sont recolorés directement. La peinture de ton propre item dans l'inventaire ne déteint plus sur l'item affiché à sa place.
- **Texture de ballon** : mets ta propre image sur le ballon standard, en PNG ou depuis le `item.json` d'un pack de textures fait pour BakkesMod. L'image est rangée entière dans le fichier du ballon, et le cache de textures partagé du jeu n'est jamais modifié.
- **Aperçu 3D du ballon** : ta texture sur la vraie forme du ballon, lue dans ton jeu, avant de l'appliquer.
- **Décal perso** : importe un décal au format AlphaConsole / BakkesMod (un fichier `.json` et ses images), regarde-le en 3D sur la voiture, puis affiche-le à la place d'un décal que tu possèdes. Seule la partie `Body` est utilisée.
- **Refaire mes swaps** : après une mise à jour du jeu, un clic réapplique tous tes swaps sur les nouveaux fichiers.
- **Favoris**, et **presets partagés par un code** à coller dans un message.
- **Jauge de boost** : mets ton image (PNG, JPG ou WebP) derrière le chiffre du boost, et la barre dans la couleur de ton choix. Seules des images changent dans le fichier du HUD.
- **Titre personnalisé** (expérimental) : affiche le texte de ton choix, avec un halo néon de la couleur de ton choix, à la place d'un de tes titres. Toi seul le vois. Contrairement aux swaps, il modifie l'interface du jeu (13 fichiers, dont `Startup.upk`), ce qui est plus risqué.
- **Recherche tolérante aux fautes** sur 8 259 items, avec filtres par catégorie et par rareté. Les décals peuvent être limités à la voiture concernée.
- **Images des items** lues directement dans ton installation du jeu, jamais téléchargées.
- **Mises à jour automatiques** : au lancement, Wrap installe la dernière version publiée ici, après avoir vérifié sa signature.
- **Liste des swaps actifs**, à retirer un par un ou avec « Tout restaurer ».
- **Presets** : enregistre un ensemble de swaps, réapplique-le en un clic, exporte-le ou importe-le en JSON.
- **7 langues**, choisies selon celle de Windows : français, anglais, espagnol, portugais, allemand, italien et néerlandais. Toute autre langue affiche l'anglais.
- **Détection automatique** du jeu (Epic Games et Steam), ou choix du dossier à la main.
- **Sécurité** : sauvegarde avec empreinte SHA-256 avant toute modification, écriture limitée au dossier `CookedPCConsole`, détection des fichiers remplacés par une mise à jour.

![Swaps actifs, avec une mise à jour du jeu détectée](docs/screenshots/swaps.png)

![Page Perso : ballon, décal, jauge de boost et titre](docs/screenshots/perso.png)

## Installation

Windows 10 ou 11, 64 bits.

1. Ouvre la page [Releases](../../releases) et télécharge l'un des deux fichiers :
   - `Wrap_x.y.z_x64-setup.exe` : installeur, pour ton compte uniquement (pas de droits administrateur) ;
   - `Wrap_x.y.z_x64_portable.exe` : version portable, sans installation.
2. Vérifie le fichier (voir [Vérifier un téléchargement](#vérifier-un-téléchargement)).
3. Lance-le. Windows SmartScreen peut afficher « Windows a protégé votre ordinateur », car l'exécutable n'est pas signé par un certificat payant. Clique sur « Informations complémentaires » puis « Exécuter quand même ».

Wrap utilise WebView2, déjà présent sur Windows 10 et 11 à jour. L'installeur ne télécharge rien.

## Utilisation

1. Le jeu peut rester ouvert. Un changement se voit quand le jeu recharge l'item : en relançant une partie, ou en redémarrant le jeu. Si le jeu garde un fichier ouvert, Wrap te demande de revenir au menu principal.
2. Au premier lancement, Wrap cherche le jeu dans Epic Games et Steam. S'il ne le trouve pas, clique sur **Choisir…** et indique le dossier du jeu (par exemple `C:\Program Files\Epic Games\rocketleague`).
3. Choisis une catégorie, puis clique sur **un item que tu possèdes**.
4. Clique sur **l'item que tu veux voir à sa place**. Seuls les items de la même catégorie sont proposés.
5. Si tu veux, choisis une couleur. Clique sur **Appliquer**, puis lance le jeu.

## Une question, un bug

- **[Discord](https://discord.gg/7ytyB7h2Td)** : de l'aide, les nouveautés, et les idées des autres.
- **Un bug** : dans Wrap, **Paramètres** → **Signaler…** copie un rapport, sans ton nom ni tes dossiers, et ouvre le salon des bugs. Tu n'as plus qu'à le coller.

## Tout restaurer

- **Dans Wrap** : ouvre **Swaps actifs**, puis clique sur **Retirer** pour un seul swap ou sur **Tout restaurer** pour tous. Chaque fichier d'origine est remis en place, après vérification de son empreinte SHA-256.
- **Sans Wrap** : dans Epic Games, ouvre la bibliothèque, puis les trois points du jeu → **Gérer** → **Vérifier**. Dans Steam : clic droit sur le jeu → **Propriétés** → **Fichiers installés** → **Vérifier l'intégrité des fichiers**. Le launcher retélécharge les fichiers modifiés.
- **À la main** : les originaux sont dans `%APPDATA%\app.wrap.local\backups\`, avec leur empreinte dans `manifest.json`. Recopie-les dans le dossier `CookedPCConsole` du jeu.

### Après une mise à jour du jeu

Une mise à jour remplace souvent les fichiers modifiés par des versions neuves. Wrap le détecte au démarrage et affiche un bandeau. Les swaps concernés ne sont plus actifs : **Refaire mes swaps** les réapplique tous sur les nouveaux fichiers, et **Oublier ces swaps** les retire de la liste, sans toucher au jeu. Wrap ne remet jamais une ancienne sauvegarde par-dessus un fichier plus récent : ça rétrograderait le fichier et pourrait faire planter le jeu.

## Pourquoi c'est safe

- **Open source.** Tout le code est ici, sous licence GPL-3.0. Aucun fichier binaire, obfusqué ou minifié n'est versionné : la CI le vérifie à chaque push (`tools/check-repo.sh`).
- **Une seule connexion réseau : les mises à jour.** Au lancement, Wrap lit un petit fichier dans les releases de ce dépôt. S'il existe une version plus récente, il télécharge l'installeur depuis GitHub, vérifie sa signature avec la clé publique incluse dans l'app, puis l'installe. Une version non signée est refusée. Rien n'est envoyé sur toi ni sur le jeu, et il n'y a ni statistiques, ni image en ligne. Les boutons Discord ouvrent seulement une invitation dans ton navigateur : le rapport de bug est copié, et c'est toi qui le colles. La CI échoue si une autre connexion apparaît dans le code (`tools/check-network.sh`).
- **Écriture limitée au dossier du jeu.** Un seul module peut écrire dans le jeu. Il n'accepte qu'un nom de fichier `.upk` nu dans `CookedPCConsole` et refuse les chemins absolus, les `..` et les liens symboliques. Des tests le vérifient sur Windows et Linux.
- **Rien d'autre n'est touché.** Wrap ne demande pas les droits administrateur. Il n'installe ni service, ni tâche planifiée, ni certificat. Il ne modifie ni le fichier `hosts`, ni le proxy système. Il ne lit ni jeton de connexion, ni cookie. En dehors du jeu et de son propre dossier, il ne lit que les listes d'installation d'Epic et de Steam (pour trouver le jeu) et les presets et textures que tu choisis d'importer.
- **Sauvegardes vérifiées.** Chaque original est copié avec son empreinte SHA-256 avant la première modification. Une sauvegarde altérée est refusée au moment de la restauration.
- **Builds publics et traçables.** Les `.exe` sont compilés par GitHub Actions à partir de ce dépôt, après les tests, à chaque tag de version. Chaque release publie l'empreinte SHA-256 de chaque fichier et une attestation de provenance signée qui relie le fichier au commit et au run qui l'ont produit.
- **Builds reproductibles.** La version du compilateur Rust est fixée (`rust-toolchain.toml`), et les dépendances sont verrouillées (`Cargo.lock`, `package-lock.json`). Tu peux recompiler la même version toi-même (voir plus bas). Sous Windows, deux compilations ne donnent pas toujours un fichier identique à l'octet près : c'est l'attestation de provenance qui prouve que la release vient bien de ce code.

### Vérifier un téléchargement

Dans PowerShell, compare le résultat avec la liste SHA-256 de la release :

```powershell
Get-FileHash .\Wrap_x.y.z_x64-setup.exe -Algorithm SHA256
```

Pour vérifier que le fichier a été compilé par ce dépôt (nécessite la [CLI GitHub](https://cli.github.com)) :

```bash
gh attestation verify Wrap_x.y.z_x64-setup.exe -R dxwyy/wrap
```

## Compiler soi-même

Prérequis : [Rust](https://rustup.rs) (la bonne version s'installe toute seule) et [Node.js](https://nodejs.org) LTS.

```bash
npm ci
npx tauri icon ui/logo.svg -o src-tauri/icons
npx tauri build --bundles nsis -- --locked
```

Les tests :

```bash
cargo test -p wrap-core
```

Un test supplémentaire peint un vrai paquet du jeu, s'il en trouve un. Le fichier n'est jamais dans le dépôt : mets `Boost_AlphaReward_SF.upk` (copié depuis ton installation) dans un dossier, puis lance `WRAP_SAMPLE_DIR=<dossier> cargo test -p wrap-core --test paint_real`.

L'interface peut aussi être développée dans un navigateur, sans le jeu ni Windows : sers le dossier du dépôt (par exemple `python3 -m http.server`) et ouvre `ui/index.html`. Des données de démo remplacent alors le backend.

## Limites connues

- Les swaps ne sont visibles que chez toi.
- Un décal ne peut remplacer qu'un décal de la même voiture.
- La texture de ballon s'applique au ballon des modes classiques. Elle doit suivre la disposition de la texture d'origine (2048×2048), sinon elle s'affiche déformée.
- Un titre personnalisé remplace un texte par un autre : si un autre joueur porte le même titre, tu verras aussi ton texte sur lui. Les titres qui contiennent un compteur de statistiques changent de texte et ne sont pas reconnus.
- La peinture reprend les données du jeu, mais certains items ont des réglages que Wrap ne reproduit pas encore exactement. Si une version peinte ne ressemble pas à celle du jeu, dis-le sur [Discord](https://discord.gg/7ytyB7h2Td) avec le nom de l'item.
- La version portable prévient qu'une mise à jour existe, mais ne peut pas se remplacer elle-même. Les versions 0.1.x n'ont pas les mises à jour automatiques : il faut installer la 0.2.0 à la main une fois.
- La lecture des images a été testée sur des fichiers reconstitués selon le format du jeu. Si une image ne peut pas être lue, l'icône de la catégorie s'affiche à la place.
- Une mise à jour du jeu peut rendre la liste d'items ou les clés obsolètes. Il faut alors une nouvelle version de Wrap.

## Avertissement

Wrap est un projet indépendant, **non affilié à Psyonix LLC ni à Epic Games, Inc.**, ni approuvé par eux. Rocket League est une marque de Psyonix LLC.

Modifier les fichiers du jeu est **contraire aux conditions d'utilisation d'Epic Games** et comporte un **risque de sanction sur ton compte**, jusqu'au bannissement. Wrap ne change que ce que ton propre jeu affiche, mais rien ne garantit qu'un outil anti-triche ne le détectera pas.

Pour fonctionner, Wrap contient les clés qui déchiffrent les en-têtes des paquets du jeu, reprises du projet VelocityRL. Leur redistribution peut être contestée par l'éditeur.

Tu utilises Wrap **à tes risques et périls**. Le logiciel est fourni sans aucune garantie (voir la licence).

## Crédits

- **[VelocityRL](https://github.com/bitsfdb/VelocityRL)** (anciennement RLItemMod), par bits ([@bitsfdb](https://github.com/bitsfdb)) et ses contributeurs, sous licence GPL-3.0 : liste des items, clés de déchiffrement, et code de lecture et de renommage des paquets, adapté dans `crates/wrap-core/src/upk/`. Détails et licence dans [`third_party/velocityrl/`](third_party/velocityrl/). La liste d'items de VelocityRL provient elle-même de [RLUPKTools](https://github.com/CrunchyRL/RLUPKTools).
- **Dépendances** : [Tauri](https://tauri.app) et `tauri-plugin-dialog`, `tauri-plugin-updater` et `tauri-plugin-single-instance` (fenêtre, dialogues, mises à jour, une seule fenêtre à la fois), [RustCrypto](https://github.com/RustCrypto) `aes` et `sha2`, `base64`, `serde` et `serde_json`, `flate2` (décompression zlib), `png` (images), `sysinfo` (détection du jeu lancé), et `tempfile` pour les tests. La liste complète et leurs licences sont dans `Cargo.lock` et `package-lock.json`.

## Licence

[GNU GPL v3.0](LICENSE). Pour signaler un problème de sécurité, voir [SECURITY.md](SECURITY.md).
