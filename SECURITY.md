# Sécurité / Security

## Signaler un problème

Si tu trouves une faille dans Veneer, **ne la publie pas dans une issue publique**.

1. Ouvre l'onglet **Security** du dépôt sur GitHub.
2. Clique sur **Report a vulnerability** : le rapport n'est visible que par les mainteneurs.
3. Décris :
   - ce qui se passe, et ce qui devrait se passer ;
   - les étapes pour le reproduire ;
   - la version de Veneer (ou le commit) et ta version de Windows ;
   - l'impact possible.

Tu recevras une réponse sous 7 jours. Une fois le problème corrigé et la nouvelle version publiée, le rapport est rendu public, avec ton nom si tu le souhaites.

## Ce qui compte comme une faille

Tout ce qui contredit ce que Veneer promet :

- une **connexion réseau**, quelle qu'elle soit ;
- une **écriture en dehors** du dossier `CookedPCConsole` du jeu (hors du dossier de données de Veneer) ;
- une **restauration** qui remet un fichier faux, altéré ou plus ancien ;
- une modification faite **pendant que le jeu tourne** ;
- un **preset** importé qui provoque autre chose qu'une liste de swaps ;
- une **release** dont le fichier ne correspond pas à son SHA-256 publié ou à son attestation de provenance ;
- la lecture de **données personnelles** (jetons de connexion, cookies, fichiers sans rapport avec le jeu).

Les sanctions de compte prononcées par Epic Games ne sont pas des failles de Veneer : c'est le risque décrit dans le README.

## Versions suivies

Seule la dernière version publiée reçoit des correctifs.

---

## Reporting an issue

If you find a vulnerability in Veneer, **do not post it in a public issue**.

1. Open the repository's **Security** tab on GitHub.
2. Click **Report a vulnerability**: only maintainers can see the report.
3. Describe:
   - what happens, and what should happen;
   - steps to reproduce it;
   - the Veneer version (or commit) and your Windows version;
   - the possible impact.

You will get an answer within 7 days. Once fixed and released, the report is made public, with your name if you wish.

## What counts as a vulnerability

Anything that breaks Veneer's promises:

- a **network connection** of any kind;
- a **write outside** the game's `CookedPCConsole` folder (other than Veneer's own data folder);
- a **restore** that puts back a wrong, tampered or older file;
- a change made **while the game is running**;
- an imported **preset** that does anything other than list swaps;
- a **release** file that does not match its published SHA-256 or provenance attestation;
- reading **personal data** (login tokens, cookies, files unrelated to the game).

Account sanctions by Epic Games are not Veneer vulnerabilities: they are the risk described in the README.

## Supported versions

Only the latest release receives fixes.
