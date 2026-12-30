# Guide de Sam Mix

- [Premiers pas](#premiers-pas)
- [Le mixeur](#le-mixeur)
- [Les branchements](#les-branchements)
- [L'égaliseur](#légaliseur)
- [Les effets](#les-effets)
- [Régler son micro](#régler-son-micro)
- [Les sons](#les-sons)
- [Le Stream Deck](#le-stream-deck)
- [Les sauvegardes](#les-sauvegardes)
- [Tous les gestes et raccourcis](#tous-les-gestes-et-raccourcis)
- [Un problème ?](#un-problème-)

## Premiers pas

1. Lance Sam Mix. Au premier démarrage, une fenêtre de mise en route t'aide à choisir ton micro et ton casque.
2. Pour que Discord, OBS ou un jeu reçoive ton mix, installe [VB-CABLE](https://vb-audio.com/Cable/) et ajoute une sortie « CABLE Input ».
3. Dans Discord, choisis « CABLE Output » comme micro, et laisse la sortie sur « Par défaut ».

Fermer la fenêtre n'arrête pas le son : Sam Mix continue près de l'horloge.

## Le mixeur

Chaque **entrée** (à gauche) et chaque **sortie** (à droite) a sa tranche : volume, Muet, Solo, et le niveau en direct. Les boutons sous le nom de l'entrée choisissent vers quelles sorties elle part.

Une entrée peut être :

- un micro ou une carte son ;
- une appli précise ;
- un type d'applis : jeux, communication, musique, navigateur, vidéo ;
- « Son du PC » : toutes les applis qui n'ont pas déjà leur entrée, donc rien n'arrive en double ;
- le lanceur de sons, un fichier audio, ou un autre PC du réseau (VBAN).

Une sortie peut être :

- un casque, des enceintes ou un écran branchés au PC ;
- une enceinte Bluetooth, ou « Toutes les enceintes Bluetooth » : chacune joue dès qu'elle se connecte ;
- une télé ou une enceinte du réseau (DLNA) ;
- un câble virtuel, pour Discord et OBS ;
- un nœud, qui renvoie vers plusieurs sorties ;
- un autre PC (VBAN).

Le bouton marche / arrêt rend l'appareil sans toucher aux flèches ni aux réglages.

« Écoute » sous une sortie indique qu'elle est pour toi. Le Solo n'agit que sur ces sorties : Discord continue de tout recevoir.

Un nom **rouge** qui clignote : l'entrée s'est arrêtée. Un nom **jaune** : le micro sature.

## Les branchements

![Branchements](branchements.png)

Tire une flèche d'une entrée vers une sortie pour les relier. Chaque flèche a son propre volume. Les blocs se déplacent, se redimensionnent, et se regroupent dans un cadre.

« Ajouter » ouvre tout ce qui peut entrer et sortir, une couleur par catégorie.

### Les nœuds

Un nœud reçoit les entrées de ton choix et les envoie vers plusieurs sorties. Éteins-le : plus rien ne part. Chaque sortie garde aussi son propre bouton.

### Télé et enceintes du réseau

1. Allume l'appareil et mets-le sur le même réseau que le PC.
2. Branchements > Ajouter > Télé et enceintes du réseau.
3. La première fois, Windows demande l'autorisation d'utiliser le réseau : accepte.

Le son arrive avec 1 à 5 secondes de retard. C'est parfait pour la musique, pas pour un jeu ou une vidéo. La télé n'est prise que s'il y a du son, et rendue dès que tu éteins la sortie, que tu l'arrêtes avec la télécommande, ou après 5 minutes de silence. Elle n'est jamais reprise toute seule, même au démarrage du PC.

### Enceintes Bluetooth et Alexa

Jumelle l'enceinte une fois dans Windows. Elle apparaît ensuite dans Ajouter > Bluetooth. Allumer sa sortie la connecte, l'éteindre la libère pour ton téléphone.

## L'égaliseur

Tire les points sur la courbe. Le spectre de ta voix ou de ta musique s'affiche derrière en direct. A et B gardent deux réglages pour les comparer.

## Les effets

![Effets](effets.png)

| Page | Effet | À quoi il sert |
|---|---|---|
| Nettoyage | Anti-larsen | Repère un sifflement qui s'installe et le coupe |
| | Anti-écho | Retire du micro ce que jouent tes enceintes. Inutile avec un casque |
| | Bruit | Enlève ventilateur, clavier et souffle. Ajoute 20 ms |
| | Porte | Coupe le micro quand tu ne parles pas |
| Voix et couleur | Voix | Transforme ta voix : grave, hélium, robot, monstre… |
| | Hauteur | Change la hauteur d'une musique |
| | Dé-esseur | Adoucit les « s » et les « ch » |
| | Saturation | Ajoute du grain et de la chaleur |
| Volume | Compresseur | Rapproche les passages forts et faibles |
| | Niveau auto | Garde ta voix au même volume, près ou loin du micro |
| | Baisse auto | Baisse la musique quand tu parles |
| | Limiteur | Le son ne dépasse jamais un plafond (sorties) |
| Espace | Largeur | De mono à très large |
| | Écho, Réverb | Répétitions et pièce |
| | Retard | Accorde deux sorties entre elles, enceintes et casque Bluetooth par exemple |

La page **Effets actifs** montre d'un coup tout ce qui agit sur chaque canal. « Son brut » coupe tous les effets sans perdre les réglages.

## Régler son micro

- **Réglage auto** (dans Préréglages) : tais-toi 3 secondes, parle 8 secondes. Sam Mix règle le gain, le bruit, la porte, l'égaliseur, le dé-esseur et le compresseur, et explique chaque choix. Compare Avant et Après, puis Garder.
- **Tester ma voix** : ta voix tourne en boucle pendant que tu tournes les boutons. Les autres ne t'entendent pas pendant ce temps.
- **Préréglages** : des réglages tout faits pour Discord, le stream, le chant, les films, les jeux…

## Les sons

![Sons](sons.png)

« Écouter » joue le son pour toi seul. « Envoyer » le joue pour les autres. Clique un son pour couper son début ou sa fin, régler son volume, son fondu, sa touche et sa couleur. Formats lus : MP3, WAV, FLAC, AAC, M4A, OGG et AIFF.

« Éditer » ouvre les effets du son : vitesse, hauteur, graves et aigus, saturation, voix, écho, réverb, à l'envers, et 18 effets tout prêts (Téléphone, Cathédrale, Démon, Écureuil…). « Garder les deux » laisse l'original à côté de la version modifiée.

« Garder 30 secondes » permet de récupérer après coup ce qui vient d'être dit. Rien n'est écrit sur le disque tant que tu ne cliques pas.

## Le Stream Deck

Réglages > Raccourcis > Stream Deck > « Installer », puis ferme et rouvre le logiciel Stream Deck.

| Touche | Effet |
|---|---|
| Jouer un son | Joue un son du lanceur |
| Changer de voix | Met ou enlève une voix sur le micro |
| Arrêter les sons | Arrête tous les sons en cours |
| Couper / rétablir | Coupe ou rétablit une entrée ou une sortie |
| Volume | Monte, baisse ou règle le volume d'une entrée, d'une sortie ou d'une flèche |
| Charger une sauvegarde | Charge une sauvegarde Sam Mix |
| Enregistrer | Démarre ou arrête l'enregistrement |

Sans Stream Deck, les mêmes actions se mettent sur des touches du clavier, dans Réglages > Raccourcis.

## Les sauvegardes

Réglages > Sauvegardes garde tes configurations à la main et trois copies automatiques. Le changement se fait en fondu. « Tout exporter » met réglages, sauvegardes et sons dans un seul fichier, pour changer de PC.

## Tous les gestes et raccourcis

Cette liste est aussi dans l'appli : appuie sur `?`.

**Tous les volumes et tous les boutons ronds**

| Ce que tu fais | Ce que ça donne |
|---|---|
| Double-clic | Taper la valeur |
| Ctrl + clic | Remettre d’origine |
| Clic droit | Menu : taper, copier, coller |
| Molette | Un cran, à choisir dans Réglages |
| Maj | Réglage fin |

**Dans la case où tu tapes**

| Ce que tu fais | Ce que ça donne |
|---|---|
| −12,5 | Va à −12,5 dB |
| 50 % | Moitié de l’amplitude, soit −6 dB |
| ++3 ou --3 | Ajoute ou enlève 3 dB |
| coupé | Descend tout en bas |
| ↑ ↓ | Change d’une unité |
| Échap | Laisse comme avant |

**Tranches**

| Ce que tu fais | Ce que ça donne |
|---|---|
| Tirer le titre | Déplacer |
| Tirer entre deux tranches | Changer la largeur (Maj : toutes) |
| Double-clic sur le titre | Réduire |
| Clic droit sur le titre | Renommer, couleur, dupliquer… |
| Ctrl + clic sur le titre | Lier plusieurs volumes |
| Nom rouge qui clignote | L’entrée s’est arrêtée. Un clic : vu |
| Nom jaune qui clignote | Le micro sature |
| Ctrl + clic sur Muet | Couper tous les autres |
| Ctrl + clic sur Solo | Garder ce solo seulement |
| Clic droit sur une sortie | Régler le niveau de chaque envoi |
| Clic sur le vumètre | Remettre à zéro le plus fort atteint |

**Clavier, sur la tranche choisie**

| Ce que tu fais | Ce que ça donne |
|---|---|
| ← → | Tranche d’à côté |
| ↑ ↓ | Volume |
| V | Taper le volume |
| 0 | Volume à 0 dB |
| M  /  S | Muet, Solo (avec Maj : les autres) |
| E  /  F  /  P | Égaliseur, Effets, Plein écran |
| G  /  L | Lier, Verrouiller le volume |
| R  /  D | Réduire la tranche, Baisser tout |
| F2  /  Suppr | Renommer, Supprimer |
| Ctrl + C  /  V  /  D | Copier, coller les effets, dupliquer |

**Branchements**

| Ce que tu fais | Ce que ça donne |
|---|---|
| Clic molette sur une flèche | L’enlever |
| Clic molette sur un bloc | Le couper, ou éteindre une sortie |
| Double-clic sur un bloc | Le réduire |
| Alt + molette sur une flèche | Son volume |
| Tirer le coin d’un bloc | Changer sa taille |
| Double-clic dans le vide | Ajouter une entrée ou une sortie |
| Ctrl + 0 | Zoom à 100 % |

**Effets, égaliseur et sons**

| Ce que tu fais | Ce que ça donne |
|---|---|
| Clic droit sur un effet | Réduire, copier, coller, masquer |
| Tirer entre deux effets | Changer leur largeur |
| Double-clic sur le titre d’un effet | Le réduire |
| Ctrl + clic sur une bande d’EQ | L’allumer ou la couper |
| Espace sur un son | L’écouter |
| Tirer un rond sur la forme d’un son | Fondu au début ou à la fin |
| Tirer le trait du Retard | Changer le retard d’une sortie |
| Alt + molette sur un son | Son volume |
| Échap, page Sons | Tout arrêter |

**Partout**

| Ce que tu fais | Ce que ça donne |
|---|---|
| Ctrl + 1 à 5 | Changer de page |
| Ctrl + Z  /  Y | Annuler, rétablir |
| Ctrl + S | Sauvegarder |
| ? ou F1 | Cette aide |

## Un problème ?

**Les autres n'entendent rien.** Vérifie que ton micro est relié à la sortie « CABLE Input », et que Discord écoute « CABLE Output ».

**J'entends une réverb ou un double.** Deux causes possibles :

- *L'appli s'entend en direct et par Sam Mix.* Une barre jaune propose de corriger. L'appli concernée doit utiliser la sortie « Par défaut » dans ses propres réglages. Pour vérifier, coupe tes sorties dans Sam Mix : tu ne dois plus rien entendre.
- *Windows ajoute un effet avant Sam Mix.* Couper la sortie de Windows n'arrête pas cet effet. Va dans Paramètres > Système > Son, ouvre ta sortie par défaut, puis mets « Améliorations audio » sur « Désactivé » et « Son spatial » sur « Désactivé ».

**La télé n'apparaît pas.** Laisse la fenêtre « Ajouter » ouverte dix secondes, télé allumée. Sinon, tape son adresse : tu la trouves dans les réglages réseau de la télé (« adresse IP »).

**La télé ne reçoit rien.** Autorise Sam Mix dans le pare-feu de Windows (Sécurité Windows > Pare-feu > Autoriser une application), puis rallume la sortie.

**J'éteins une enceinte, mais elle joue encore.** Windows l'a prise comme sortie par défaut en la connectant : les applis y jouent directement. Clique sur le bouton de la barre jaune pour remettre la bonne sortie. Sam Mix la gardera ensuite (Réglages > Son).

**Ça craque.** Réglages > Son > Latence sûre.

**On m'entend en écho.** Le micro reprend tes enceintes : allume l'Anti-écho, ou mets un casque. Laisse-lui une demi-minute de son pour apprendre ta pièce.

**Autre chose.** Ouvre une *issue* avec ce que tu faisais, ta version de Windows et, s'il existe, le fichier `%APPDATA%\Sam Mix\journal.txt`.
