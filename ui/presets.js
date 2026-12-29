// Préréglages : une base saine par usage. On part toujours d'effets éteints, puis on allume ce qui sert.
import { makeBands } from './eq.js';

const eq = (...b) => ({ on: true, bands: makeBands(b) }), flat = { on: true, bands: [] }, on = o => ({ on: true, ...o });
const LC = (f, s = 24) => ['lowCut', f, 0, .707, s], HC = (f, s = 24) => ['highCut', f, 0, .707, s], LS = (f, g) => ['lowShelf', f, g, .707], HS = (f, g) => ['highShelf', f, g, .707], B = (f, g, q = 1) => ['bell', f, g, q];
const NO = on => ({ on });
export const OFF = {
  mic: { denoise: NO(false), gate: NO(false), deess: NO(false), comp: NO(false), level: NO(false), sat: NO(false), pitch: NO(false), width: NO(false), echo: NO(false), reverb: NO(false), eq: flat },
  out: { comp: { on: false, threshold: -18, ratio: 2, attack: 20, release: 200 }, width: NO(false), limiter: on(), eq: flat },
};
OFF.app = OFF.mic;

// [nom, explication, réglages]
const MIC = {
  'Discord': [
    ['Discord, voix claire', 'Le bon point de départ : propre, claire, volume stable.', { eq: eq(LC(85), B(260, -3, 1.1), B(3800, 3, .9), HS(10500, 2)), denoise: on({ amount: 90 }), gate: on({ threshold: -48, range: -30 }), deess: on(), comp: on({ threshold: -24, ratio: 3, makeup: 4 }) }],
    ['Discord en jeu', 'Coupe clavier et souris, ne laisse passer que la voix.', { eq: eq(LC(95), B(280, -3, 1.1), B(3500, 3, .9)), denoise: on({ amount: 100 }), gate: on({ threshold: -40, range: -80, hold: 200 }), level: on({ target: -20, max: 10 }), comp: on({ threshold: -24, ratio: 4, makeup: 4 }) }],
    ['Micro de casque', 'Redonne du corps à un micro-casque fin et nasillard.', { eq: eq(LC(90), LS(190, 4), B(900, -3, 1.2), B(2600, -2, 1.4), HS(9000, 3)), denoise: on({ amount: 95 }), gate: on({ threshold: -46, range: -40 }), comp: on({ threshold: -24, ratio: 3, makeup: 4 }) }],
    ['PC bruyant', 'Ventilateur, souffle, chauffage : tout s’efface.', { eq: eq(LC(120, 36), B(300, -2, 1), B(4000, 2.5, .9)), denoise: on({ amount: 100 }), gate: on({ threshold: -42, range: -70, hold: 180 }), comp: on({ threshold: -26, ratio: 3, makeup: 4 }) }],
    ['Chambre qui résonne', 'Réduit l’effet salle de bain.', { eq: eq(LC(110), B(320, -4, .9), B(650, -3, 1.2), HS(7500, -1.5)), denoise: on({ amount: 100 }), gate: on({ threshold: -40, range: -45, hold: 90, release: 90 }), comp: on({ threshold: -20, ratio: 2, makeup: 2 }) }],
    ['Je parle doucement', 'Remonte une petite voix sans remonter le bruit.', { eq: eq(LC(85), B(250, -2, 1), B(3600, 3, .9)), denoise: on({ amount: 100 }), gate: on({ threshold: -56, range: -30 }), level: on({ target: -18, max: 18 }), comp: on({ threshold: -30, ratio: 4, makeup: 6 }) }],
    ['Je crie souvent', 'Les cris ne saturent plus et ne font plus sursauter.', { eq: eq(LC(90), B(3000, -2, 1), B(5200, 1.5, 1)), denoise: on({ amount: 85 }), gate: on({ threshold: -44, range: -40 }), level: on({ target: -21, max: 6, speed: 800 }), comp: on({ threshold: -26, ratio: 8, attack: 1.5, release: 90, makeup: 3 }) }],
  ],
  'Stream et vidéo': [
    ['Stream Twitch', 'Présente et posée par-dessus un jeu.', { eq: eq(LC(75), LS(150, 2), B(340, -3, 1.1), B(4200, 3.5, .9), HS(10000, 2.5)), denoise: on({ amount: 90 }), gate: on({ threshold: -46, range: -35 }), deess: on(), comp: on({ threshold: -26, ratio: 4, attack: 5, makeup: 6 }) }],
    ['Vidéo YouTube', 'Voix dynamique, proche, qui accroche.', { eq: eq(LC(80), LS(140, 1.5), B(300, -3, 1), B(4500, 3.5, .8), HS(11000, 3)), denoise: on({ amount: 80 }), gate: on({ threshold: -50, range: -24 }), deess: on({ threshold: -34, range: -10 }), comp: on({ threshold: -24, ratio: 3.5, attack: 6, makeup: 5 }), sat: on({ drive: 10 }) }],
    ['Podcast', 'Chaleureuse, régulière, agréable longtemps.', { eq: eq(LC(70), LS(130, 2.5), B(400, -2.5, 1), B(3200, 2, .9), HS(9500, 1.5)), denoise: on({ amount: 70 }), gate: on({ threshold: -52, range: -18, release: 300 }), deess: on(), level: on({ target: -19, max: 8, speed: 2500 }), comp: on({ threshold: -22, ratio: 2.5, attack: 12, makeup: 3 }) }],
    ['Voix off', 'Grave et nette, comme une bande-annonce.', { eq: eq(LC(55), LS(120, 4), B(420, -3, 1.1), B(3600, 2.5, .9), HS(10500, 2)), denoise: on({ amount: 80 }), gate: on({ threshold: -54, range: -20 }), deess: on(), comp: on({ threshold: -26, ratio: 4, attack: 10, makeup: 6 }), sat: on({ drive: 14 }) }],
    ['Radio FM', 'Dense et énergique, toujours au premier plan.', { eq: eq(LC(70), LS(140, 3), B(380, -3.5, 1.2), B(4200, 3.5, .9), HS(9500, 3)), denoise: on({ amount: 90 }), gate: on({ threshold: -46, range: -40 }), deess: on({ range: -12 }), comp: on({ threshold: -30, ratio: 6, attack: 3, makeup: 8 }), sat: on({ drive: 18 }) }],
    ['Tutoriel', 'Chaque mot se comprend, même sur un téléphone.', { eq: eq(LC(110), B(280, -3, 1), B(2800, 3, .8), B(5000, 2, 1)), denoise: on({ amount: 95 }), gate: on({ threshold: -48, range: -30 }), deess: on(), level: on({ target: -18, max: 10 }), comp: on({ threshold: -22, ratio: 3, makeup: 3 }) }],
    ['ASMR', 'Garde tous les détails, aucun son n’est coupé.', { eq: eq(LC(45), B(250, -1.5, 1), HS(8000, 4)), denoise: on({ amount: 35 }), comp: on({ threshold: -40, ratio: 2, attack: 20, release: 250, makeup: 8 }) }],
  ],
  'Appels et chant': [
    ['Réunion', 'Sobre et compréhensible, sans effet.', { eq: eq(LC(100), B(300, -2, 1), B(3000, 2.5, .8)), denoise: on({ amount: 100 }), gate: on({ threshold: -48, range: -25 }), level: on({ target: -20, max: 10 }), comp: on({ threshold: -22, ratio: 2.5, makeup: 2 }) }],
    ['Chant', 'Compression douce et belle réverb.', { eq: eq(LC(90), B(300, -2, 1), B(3500, 2, .8), HS(11000, 3)), comp: on({ threshold: -20, ratio: 3, attack: 12, makeup: 3 }), deess: on(), reverb: on({ size: 55, damp: 35, pre: 25, mix: 22 }) }],
    ['Karaoké', 'Écho et réverb qui pardonnent tout.', { eq: eq(LC(110), B(400, -2, 1), HS(9000, 2)), comp: on({ threshold: -24, ratio: 4, makeup: 5 }), echo: on({ time: 280, feedback: 25, tone: 4500, mix: 16 }), reverb: on({ size: 60, damp: 45, pre: 20, mix: 24 }) }],
    ['Rap', 'Sèche, devant, avec du mordant.', { eq: eq(LC(85), B(350, -3, 1.1), B(2500, 2, 1), HS(9500, 3.5)), gate: on({ threshold: -46, range: -40 }), deess: on(), comp: on({ threshold: -26, ratio: 6, attack: 3, release: 80, makeup: 6 }), sat: on({ drive: 16 }), echo: on({ time: 190, feedback: 12, tone: 3500, mix: 8 }) }],
    ['Instrument', 'Naturel, juste un peu de tenue. Aucun filtre de voix.', { eq: eq(LC(40, 12), HS(9000, 1.5)), comp: on({ threshold: -20, ratio: 2, attack: 25, release: 200, makeup: 2 }) }],
  ],
  'Pour rire': [
    ['Talkie-walkie', 'Petit haut-parleur qui grésille.', { eq: eq(LC(420, 48), B(1600, 5, .8), HC(3300, 48)), gate: on({ threshold: -42 }), comp: on({ threshold: -30, ratio: 8, makeup: 8 }), sat: on({ drive: 70 }) }],
    ['Vieux téléphone', 'Un appel de 1995.', { eq: eq(LC(350, 48), B(1200, 4, .8), HC(3400, 48)), comp: on({ threshold: -28, ratio: 6, makeup: 6 }), sat: on({ drive: 25 }) }],
    ['Mégaphone', 'Tout le quartier t’entend.', { eq: eq(LC(500, 36), B(1800, 7, 1), HC(4200, 36)), comp: on({ threshold: -34, ratio: 12, makeup: 10 }), sat: on({ drive: 85 }), echo: on({ time: 130, feedback: 18, tone: 2500, mix: 14 }) }],
    ['Cathédrale', 'Voix immense et lointaine.', { eq: eq(LC(120)), comp: on({ threshold: -22, ratio: 3, makeup: 3 }), reverb: on({ size: 95, damp: 25, pre: 60, mix: 50 }) }],
    ['Sous l’eau', 'Étouffée et profonde.', { eq: eq(HC(550, 36), LS(160, 4)), reverb: on({ size: 45, damp: 80, pre: 5, mix: 35 }) }],
  ],
};
const APP = {
  'Ciné et séries': [
    ['Film d’action', 'Basses solides, image large, explosions tenues.', { eq: eq(LS(70, 4), B(260, -1.5, .9), B(3000, 1.5, .9), HS(9000, 1.5)), width: on({ amount: 125 }), comp: on({ threshold: -18, ratio: 2, attack: 25, release: 250, makeup: 2 }) }],
    ['Dialogues clairs', 'On comprend enfin ce qu’ils disent.', { eq: eq(LS(140, -4), B(350, -2, 1), B(2400, 4, .7), B(5000, 2, 1)), comp: on({ threshold: -28, ratio: 3, attack: 10, release: 250, makeup: 5 }) }],
    ['Film le soir', 'Explosions calmées, chuchotements remontés.', { eq: eq(LS(120, -7), B(2500, 3, .8)), comp: on({ threshold: -34, ratio: 5, attack: 5, release: 350, makeup: 9 }) }],
    ['Grande salle', 'La profondeur d’un cinéma, au casque.', { eq: eq(LS(75, 3), HS(9500, 1.5)), width: on({ amount: 140 }), reverb: on({ size: 48, damp: 60, pre: 22, mix: 9 }) }],
    ['Série', 'Volume égal d’un épisode à l’autre.', { eq: eq(LS(110, -2), B(2600, 2.5, .8)), level: on({ target: -20, max: 10, speed: 3000 }), comp: on({ threshold: -24, ratio: 2.5, release: 250, makeup: 2 }) }],
    ['Animé', 'Voix vives, musique ample, aigus adoucis.', { eq: eq(LS(90, 2.5), B(2200, 2, .8), B(7000, -2, 1.5), HS(12000, 1)), width: on({ amount: 115 }), comp: on({ threshold: -22, ratio: 2.5, makeup: 2 }) }],
    ['Film d’horreur', 'Les petits bruits ressortent, les sursauts restent supportables.', { eq: eq(LS(55, 3), B(4500, 3, .8), HS(10000, 2)), width: on({ amount: 135 }), comp: on({ threshold: -36, ratio: 3, attack: 4, release: 300, makeup: 7 }) }],
  ],
  'YouTube et web': [
    ['Vidéo YouTube', 'Voix devant, volume stable entre deux vidéos.', { eq: eq(LS(100, -1.5), B(300, -1.5, 1), B(3000, 2.5, .8)), level: on({ target: -19, max: 12, speed: 2000 }), comp: on({ threshold: -22, ratio: 2.5, makeup: 2 }) }],
    ['Podcast et interview', 'Tout le monde à la même hauteur.', { eq: eq(LC(75), LS(150, 1.5), B(350, -2, 1), B(3200, 2.5, .8)), level: on({ target: -18, max: 14, speed: 1500 }), comp: on({ threshold: -26, ratio: 3, makeup: 3 }) }],
    ['Cours et tutoriel', 'Répare un micro médiocre.', { eq: eq(LC(130), B(400, -3, 1), B(2600, 4, .7), HC(11000, 12)), denoise: on({ amount: 70 }), level: on({ target: -18, max: 14 }), comp: on({ threshold: -26, ratio: 3, makeup: 3 }) }],
    ['Stream Twitch', 'Le streamer d’abord, le jeu derrière.', { eq: eq(LS(110, -3), B(2800, 3, .8)), level: on({ target: -20, max: 10 }), comp: on({ threshold: -24, ratio: 3, release: 200, makeup: 3 }) }],
    ['Shorts et TikTok', 'Fini les vidéos trois fois trop fortes.', { eq: eq(B(3500, -1.5, 1)), level: on({ target: -21, max: 6, speed: 500 }), comp: on({ threshold: -26, ratio: 8, attack: 2, release: 120, makeup: 3 }) }],
  ],
  'Discord et appels': [
    ['Amis au même volume', 'Celui qui crie et celui qui chuchote s’équilibrent.', { eq: eq(LC(90), B(3000, 2, .8)), level: on({ target: -20, max: 14, speed: 900 }), comp: on({ threshold: -26, ratio: 4, attack: 3, makeup: 4 }) }],
    ['Voix des amis au-dessus du jeu', 'Voix fines et perçantes, faciles à suivre en pleine action.', { eq: eq(LC(180), B(2800, 5, .8), HC(9000, 12)), level: on({ target: -18, max: 10 }), comp: on({ threshold: -26, ratio: 4, makeup: 4 }) }],
    ['Ami avec un mauvais micro', 'Enlève souffle, grondement et sifflantes.', { eq: eq(LC(130, 36), B(500, -3, 1), B(3000, 3, .8), HC(8500)), denoise: on({ amount: 100 }), deess: on({ threshold: -36, range: -12 }), comp: on({ threshold: -26, ratio: 4, makeup: 4 }) }],
    ['Appel vidéo', 'Doux et compréhensible pendant des heures.', { eq: eq(LC(120), B(350, -2, 1), B(2500, 2.5, .8), HS(8000, -2)), level: on({ target: -21, max: 10 }) }],
  ],
  'Jeux': [
    ['FPS, bruits de pas', 'Pas et rechargements ressortent, explosions en retrait.', { eq: eq(LS(120, -6), B(2600, 5, .8), B(5200, 3.5, 1.1)), comp: on({ threshold: -32, ratio: 4, attack: 2, release: 90, makeup: 7 }) }],
    ['Battle royale', 'Pas et tirs lointains, sans fatiguer les oreilles.', { eq: eq(LS(100, -4), B(1800, 2.5, 1), B(3400, 4, .9), HS(10000, -1)), width: on({ amount: 115 }), comp: on({ threshold: -28, ratio: 3, attack: 4, release: 120, makeup: 5 }) }],
    ['Jeu d’aventure', 'Ample et immersif.', { eq: eq(LS(75, 3), B(300, -1.5, .9), HS(9000, 2)), width: on({ amount: 130 }) }],
    ['Jeu de voiture', 'Moteur plein, vitesse, sans bouillie.', { eq: eq(LS(65, 4), B(250, -2.5, 1), B(4000, 1.5, .9)), width: on({ amount: 125 }), comp: on({ threshold: -18, ratio: 2, makeup: 1 }) }],
    ['Jeu le soir', 'Rien ne réveille la maison.', { eq: eq(LS(140, -9), B(2500, 2, .8)), comp: on({ threshold: -34, ratio: 6, attack: 3, release: 250, makeup: 8 }) }],
    ['Jeu derrière le stream', 'Laisse la place à ta voix.', { eq: eq(B(300, -2, .8), B(3200, -4, .7)), comp: on({ threshold: -24, ratio: 3, makeup: 1 }) }],
    ['Rétro', 'Bips adoucis, vieille télé.', { eq: eq(LC(90, 12), LS(160, 2), HC(7500, 12)), sat: on({ drive: 15 }) }],
  ],
  'Musique': [
    ['Grosses basses', 'Le bas du spectre prend de la place.', { eq: eq(LS(75, 6), B(260, -2.5, .9), HS(9000, 1)) }],
    ['Soirée', 'Basses et brillance, prêt pour les enceintes.', { eq: eq(LS(80, 5), B(350, -2.5, .8), B(3500, 1, 1), HS(9500, 3.5)), comp: on({ threshold: -16, ratio: 2, attack: 20, makeup: 1 }) }],
    ['Voix devant', 'Rapproche le chanteur.', { eq: eq(LS(100, -1.5), B(1500, 2, .8), B(3500, 2.5, .9)) }],
    ['Acoustique', 'Naturel, de l’air, du bois.', { eq: eq(LS(110, 1), B(450, -1.5, .9), B(5000, 1.5, .8), HS(11000, 2)), width: on({ amount: 110 }) }],
    ['Rap et trap', 'Sub profond, voix nette.', { eq: eq(LS(55, 5.5), B(220, -2.5, 1), B(3000, 2, .9), HS(10000, 2)) }],
    ['Électro', 'Impact et largeur.', { eq: eq(LS(60, 4), B(400, -2, .9), HS(8500, 3)), width: on({ amount: 125 }) }],
    ['Rock et métal', 'Guitares pleines, voix qui passe.', { eq: eq(LS(90, 2.5), B(500, -2, 1), B(2500, 2, .9), HS(8000, 1.5)) }],
    ['Concert', 'Comme au milieu de la fosse.', { eq: eq(LS(80, 3), B(3000, -1, .8)), width: on({ amount: 145 }), reverb: on({ size: 72, damp: 45, pre: 30, mix: 18 }) }],
    ['Lo-fi', 'Ouaté, chaud, pour travailler.', { eq: eq(LC(60, 12), LS(180, 2.5), HC(6500, 12)), sat: on({ drive: 22 }) }],
    ['Slowed et réverb', 'Plus grave, plus loin.', { eq: eq(LS(90, 3), HS(7000, -3)), pitch: on({ semis: -3 }), reverb: on({ size: 78, damp: 45, pre: 30, mix: 32 }) }],
    ['Nightcore', 'Plus aiguë et pétillante.', { eq: eq(LS(100, 2), HS(9000, 1.5)), pitch: on({ semis: 3 }) }],
    ['Musique de fond', 'Discrète sous une conversation.', { eq: eq(LS(120, -3), B(2800, -4, .7)), level: on({ target: -27, max: 6, speed: 3000 }) }],
  ],
};
const OUT = {
  'Casque': [
    ['Neutre', 'Rien n’est changé, seul le limiteur protège.', {}],
    ['Ciné au casque', 'Basses et profondeur pour les films.', { eq: eq(LS(65, 3.5), B(280, -1.5, .9), HS(9500, 1.5)), width: on({ amount: 120 }) }],
    ['Jeu compétitif', 'Détails et direction des sons.', { eq: eq(LS(110, -4), B(2800, 3.5, .8), B(6000, 2, 1)), width: on({ amount: 112 }) }],
    ['Musique', 'Un léger sourire, agréable partout.', { eq: eq(LS(80, 2.5), B(600, -1, .8), HS(9000, 2)) }],
    ['Casque trop agressif', 'Adoucit les aigus qui piquent.', { eq: eq(B(3200, -2, 1), B(7500, -4, 1.4), HS(11000, -1.5)) }],
    ['Casque trop sourd', 'Rend de la clarté.', { eq: eq(LS(180, -2.5), B(3000, 2.5, .8), HS(8500, 4)) }],
    ['Longues sessions', 'Doux et stable, pour jouer des heures.', { eq: eq(B(3500, -2, .9), HS(8000, -2)), comp: on({ threshold: -20, ratio: 2, attack: 15, release: 250 }), limiter: on({ ceiling: -4 }) }],
    ['Oreilles protégées', 'Aucun pic ne dépasse un niveau raisonnable.', { comp: on({ threshold: -24, ratio: 4, attack: 2, release: 150 }), limiter: on({ ceiling: -10 }) }],
  ],
  'Enceintes': [
    ['Petites enceintes', 'Plus de rondeur sans les faire souffrir.', { eq: eq(LC(65), LS(140, 3.5), B(3500, 1.5, .9), HS(10000, 1.5)) }],
    ['Caisson de basse', 'Des basses pleines mais tenues.', { eq: eq(LC(28), LS(65, 4), B(140, -1.5, 1)), comp: on({ threshold: -14, ratio: 2, attack: 20, release: 200 }) }],
    ['Enceintes collées au mur', 'Retire le grave qui bourdonne.', { eq: eq(LS(130, -4.5), B(220, -2.5, 1)) }],
    ['PC portable', 'Audible malgré des haut-parleurs minuscules.', { eq: eq(LC(150), B(250, 3, .9), B(2500, 2.5, .8)), comp: on({ threshold: -26, ratio: 4, attack: 5, makeup: 6 }) }],
    ['Télé et canapé', 'Dialogues clairs à distance.', { eq: eq(LS(120, -2), B(2500, 3, .7), HS(9000, 1.5)), comp: on({ threshold: -26, ratio: 3, release: 250, makeup: 4 }) }],
    ['Soirée', 'Fort, plein, sans distorsion.', { eq: eq(LS(75, 4.5), B(350, -2, .8), HS(9000, 3)), comp: on({ threshold: -16, ratio: 3, attack: 10, makeup: 2 }), limiter: on({ ceiling: -1.5 }) }],
    ['La nuit', 'Basses réduites, volume égal.', { eq: eq(LS(140, -9), B(2500, 2, .8)), comp: on({ threshold: -34, ratio: 5, attack: 5, release: 350, makeup: 6 }), limiter: on({ ceiling: -8 }) }],
  ],
  'Vers Discord et le stream': [
    ['Micro virtuel propre', 'Voix et sons mélangés sans jamais saturer Discord.', { eq: eq(LC(50, 12)), comp: on({ threshold: -16, ratio: 2, attack: 10, release: 180 }), limiter: on({ ceiling: -3 }) }],
    ['Volume constant', 'Tes amis n’ont plus à toucher ton curseur.', { comp: on({ threshold: -26, ratio: 4, attack: 5, release: 200, makeup: 5 }), limiter: on({ ceiling: -3 }) }],
    ['Stream', 'Dense et maîtrisé, au standard des plateformes.', { eq: eq(LC(30, 12), HS(10000, 1)), comp: on({ threshold: -20, ratio: 2.5, attack: 15, release: 200, makeup: 3 }), limiter: on({ ceiling: -1.5 }) }],
    ['Soundboard supportable', 'Les sons trop forts sont rattrapés pour les autres.', { comp: on({ threshold: -24, ratio: 10, attack: 1, release: 120, makeup: 3 }), limiter: on({ ceiling: -6 }) }],
  ],
};
export const PRESETS = { mic: MIC, app: APP, out: OUT };
