<p align="center"><img src="docs/logo.png" width="110" alt="Logo de Sam Mix"></p>
<h1 align="center">Sam Mix</h1>
<p align="center">Une table de mixage pour Windows : ton micro, tes applis et tes sons, chacun réglé à part et envoyé où tu veux.</p>
<p align="center"><a href="https://github.com/Spiel3D/sam-mix/raw/main/telechargement/Sam-Mix.zip"><b>Télécharger pour Windows</b></a> · <a href="docs/guide.md">Guide</a> · <a href="CHANGELOG.md">Nouveautés</a></p>

![Le mixeur](docs/mixeur.png)

## Télécharger

1. **[Télécharge Sam Mix 1.7.0](https://github.com/Spiel3D/sam-mix/raw/main/telechargement/Sam-Mix.zip)** (2,5 Mo) et décompresse-le.
2. Lance `Sam Mix Installation.exe`.
3. Pour envoyer ton mix dans Discord ou OBS, installe aussi [VB-CABLE](https://vb-audio.com/Cable/), puis choisis « CABLE Output » comme micro dans Discord.

Il faut un Windows récent en 64 bits : Windows 11, ou Windows 10 à jour.

> Windows peut afficher « Windows a protégé votre ordinateur », car l'appli n'a pas de signature payante. Clique « Informations complémentaires », puis « Exécuter quand même ».

## Ce que ça fait

**Mélanger**
- Chaque micro, appli ou type d'applis (jeux, communication, musique…) a son volume, ses effets et ses destinations.
- « Son du PC » prend toutes les applis d'un coup, sans doublon et sans pilote.
- Les branchements se font en tirant des flèches, et chaque flèche a son volume.
- Casque, enceintes, Bluetooth, télé du réseau : chaque sortie s'allume et s'éteint d'un clic sans perdre ses réglages. Un nœud en commande plusieurs à la fois.

**Soigner le son**
- Égaliseur à la souris, avec le spectre en direct et la comparaison A/B.
- Anti-larsen, anti-écho, réduction de bruit, porte, dé-esseur, compresseur, niveau automatique, limiteur, écho, réverb.
- Réglage automatique du micro : tu parles 8 secondes, il règle tout et explique ses choix.
- Voix transformées, et des préréglages pour Discord, le stream, les films, les jeux et la musique.

**Jouer des sons**
- Une banque de sons à envoyer dans Discord, avec une pré-écoute pour toi seul.
- Éditer un son : vitesse, hauteur, écho, réverb, à l'envers, ou un effet tout prêt. L'original reste intact.
- Garder les 30 dernières secondes, enregistrer un son, régler son fondu.

**Aller vite**
- Plugin Stream Deck et raccourcis clavier : sons, voix, volumes, muet, sauvegardes.
- Sauvegardes automatiques, et export de tout en un seul fichier.

| Effets | Branchements | Sons |
|---|---|---|
| ![Effets](docs/effets.png) | ![Branchements](docs/branchements.png) | ![Sons](docs/sons.png) |

## En savoir plus

- [Guide complet](docs/guide.md) : chaque page, chaque effet, tous les raccourcis, et quoi faire en cas de problème.
- [Comment c'est fait](docs/architecture.md) : le moteur audio, l'organisation du code, la compilation.
- [Historique des versions](CHANGELOG.md).

## Vie privée

Tout reste sur ton PC. Sam Mix n'a ni compte, ni statistiques, ni publicité. Il n'utilise ton réseau que dans deux cas : quand tu ouvres « Ajouter une sortie », pour trouver tes télés et tes enceintes, et quand tu envoies du son vers l'une d'elles ou vers un autre PC (VBAN). Rien ne part sur Internet.

## Merci à

[RNNoise](https://jmvalin.ca/demo/rnnoise/) et sa version Rust [nnnoiseless](https://github.com/jneem/nnnoiseless) pour la réduction de bruit, [Symphonia](https://github.com/pdeljanov/Symphonia) pour la lecture des fichiers, [wry](https://github.com/tauri-apps/wry) pour la fenêtre, et la police [Sofia Sans](https://github.com/lettersoup/Sofia-Sans). La liste complète est dans [dist/Licences.txt](dist/Licences.txt).
