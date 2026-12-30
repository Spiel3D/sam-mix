# Comment c'est fait

```
micros, applis ──► file ──► ENTRÉE : anti-écho, gain, effets ──► envois ──► SORTIE : EQ, limiteur, retard ──► file ──► casque, CABLE
                                        ▲                                        │
                                        └──────── mesures ─────► fenêtre ◄───────┘
```

## Le moteur

- Il tourne à 48 kHz en stéréo, par blocs de 120 échantillons (2,5 ms).
- Le calcul ne réserve pas de mémoire et ne prend aucun verrou bloquant : rien ne peut le faire attendre.
- Chaque appareil a sa propre horloge. Un rééchantillonnage à vitesse variable les garde ensemble, sans jamais dépasser 500 ppm de correction.
- Le son d'une appli est pris directement auprès de Windows (WASAPI, *process loopback*), sans pilote.

## L'interface

Du JavaScript sans framework, affiché dans une fenêtre WebView2. Elle parle au moteur par un petit serveur local, limité à `127.0.0.1` et protégé par un jeton. Quand la fenêtre est fermée, l'affichage quitte la mémoire et le son continue.

## Où est quoi

| Dossier | Contenu |
|---|---|
| `src/engine.rs` | Le moteur : entrées, envois, sorties |
| `src/dsp/` | Les traitements : égaliseur, dynamique, anti-larsen, anti-écho, voix, effets |
| `src/config.rs` | Les réglages, enregistrés en JSON, et leurs limites |
| `src/app.rs`, `src/server.rs` | Les commandes et la liaison avec la fenêtre |
| `src/sounds.rs`, `src/capture.rs` | Le lanceur de sons et les prises de son |
| `src/render.rs` | Les effets des sons, calculés une fois puis gardés tout prêts |
| `src/net.rs` | Télés et enceintes du réseau (UPnP / DLNA) et l'encodeur FLAC |
| `src/win/` | Tout ce qui est propre à Windows |
| `src/sim.rs` | De faux périphériques pour travailler sous Linux |
| `src/bin/sam-deck.rs`, `deck/` | Le plugin Stream Deck |
| `ui/` | L'interface |
| `installer/` | L'installateur NSIS |

## Compiler

L'exécutable Windows se construit depuis Linux. Il faut Rust 1.91 avec ses sources (`rust-src`), mingw-w64 et NSIS.

```bash
./build-windows.sh
cp target/x86_64-pc-windows-gnu/release/sam-{mix,deck}.exe dist/
cd installer && makensis -DVERSION=1.7.1 sam-mix.nsi
```

`build-windows.sh` cherche Rust dans `/usr/lib/rust-1.91/bin` (paquet Debian et Ubuntu), puis dans le `PATH`.

## Essayer sans Windows

```bash
cargo test --lib   # les essais du moteur
cargo run          # l'appli avec de faux périphériques
```

`cargo run` écrit l'adresse de l'interface dans `url.txt`, dans le dossier de réglages (`SAM_MIX_DIR` permet d'en choisir un autre). Ouvre-la dans un navigateur.
