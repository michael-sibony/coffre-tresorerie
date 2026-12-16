# Sécurité

## Modèle de menace

| Actif à protéger | Menace | Parade |
|---|---|---|
| Fonds des entreprises dans le coffre | vol par une clé d'administration compromise | aucune fonction ne permet de sortir les fonds d'autrui ; l'administration passe par un timelock |
| Prix de la part | manipulation par un don massif (attaque par inflation) | décalage de 6 décimales sur les parts, test dédié |
| Prix de la part | rendement gonflé par un opérateur | versement plafonné à 0,10 % de l'encours, au plus une fois par jour |
| Conformité (KYC) | dépôt ou détention de parts par une adresse non vérifiée | liste blanche vérifiée au dépôt (payeur et bénéficiaire), au transfert et au retrait vers un tiers |
| Continuité | bug découvert en production | pause immédiate par le gardien, reprise seulement par le timelock |
| Données de l'API | réorganisation de la chaîne, arrêt brutal de l'indexeur | confirmations, contrôle du hash du dernier bloc, retour arrière, écriture en une transaction |
| Robinet de test | vidage par un robot | 10 000 tEUR par adresse et par jour, plafond total |

Hors périmètre : la sécurité du portefeuille de l'utilisateur, le gel d'adresses par l'émetteur d'un vrai stablecoin, le nœud RPC (une source unique, à doubler en production).

## Revue de sécurité

Revue faite pendant le développement. Chaque constat a été corrigé et couvert par un test.

### C-1 (critique) : attaque par inflation du premier dépôt

Un premier déposant dépose 1 unité puis envoie un gros montant directement au coffre. Sans protection, le prix de la part explose et le dépôt suivant reçoit 0 part : l'attaquant récupère les fonds de la victime.

Correction : `_decimalsOffset()` renvoie 6 (parts virtuelles d'OpenZeppelin). L'attaque coûte à l'attaquant la moitié de son don environ et la victime garde plus de 99,9 % de sa mise.
Test : `test_AttaqueParInflationNonRentable`.

### H-1 (élevé) : le payeur d'un dépôt n'était pas contrôlé

`deposit(montant, bénéficiaire)` ne vérifiait que le bénéficiaire. Une adresse non vérifiée pouvait faire entrer des fonds pour le compte d'une entreprise vérifiée, ce qui contourne le contrôle de l'origine des fonds.

Correction : `_deposit` exige que l'appelant soit sur la liste blanche.
Test : `test_DepotPourUnTiersExigeQueLePayeurSoitVerifie`.

### H-2 (élevé) : les parts pouvaient sortir de la liste blanche

Les parts sont un ERC-20 : sans contrôle, une entreprise vérifiée pouvait les transférer à n'importe qui.

Correction : `_update` refuse tout transfert dont l'émetteur ou le destinataire n'est pas vérifié (création et destruction des parts restent possibles).
Test : `test_PartsNeCirculentQuEntreVerifies`.

### H-3 (élevé) : retrait vers une adresse quelconque

`withdraw(montant, destinataire, détenteur)` permettait d'envoyer les fonds vers une adresse non vérifiée.

Correction : `_withdraw` n'accepte que le détenteur lui-même ou une entreprise vérifiée. Une entreprise retirée de la liste peut toujours sortir ses fonds, vers elle-même.
Tests : `test_RetraitVersUnTiersNonVerifieRefuse`, `test_EntrepriseRetireeDeLaListePeutSortirChezElle`.

### M-1 (moyen) : la pause ne bloquait pas les transferts de parts

Correction : `_update` appelle `_requireNotPaused()`.
Test : `test_TransfertBloqueEnPause`.

### M-2 (moyen) : un gardien pouvait relancer le coffre seul

Une clé de gardien volée aurait pu annuler une pause d'urgence.

Correction : `unpause` est réservé à `DEFAULT_ADMIN_ROLE`, détenu par le timelock uniquement.
Test : `test_PauseBloqueToutEtSeulLeTimelockRelance`.

### M-3 (moyen) : rendement sans limite

Un opérateur compromis pouvait gonfler le prix de la part juste avant de revendre.

Correction : plafond de 0,10 % de l'encours par versement et intervalle de 24 heures.
Tests : `test_RendementPlafonne`, `test_RendementUneFoisParJour`.

### M-4 (moyen) : indexeur et réorganisations

Un événement d'un bloc orphelin serait resté en base.

Correction : n'indexer que les blocs confirmés, comparer le hash du dernier bloc indexé à chaque passage, revenir en arrière et effacer ce qui suit en cas d'écart. Écriture des événements et du point de reprise dans la même transaction.
Tests : `revient_en_arriere_apres_une_reorganisation`, `reorganisation_plus_profonde_que_le_debut_repart_de_zero`, `rejouer_les_memes_blocs_ne_cree_pas_de_doublon`.

## Risques acceptés sur le réseau de test

- Un seul opérateur détient les rôles gardien, KYC et rendement, et il est le seul proposant du timelock. En production : multisignature et séparation des rôles (voir [DEPLOY.md](DEPLOY.md)).
- Délai du timelock d'une heure, contre 48 heures recommandées en production.
- Contrats non modifiables (pas de proxy) : plus simple à auditer, mais une correction demande un nouveau coffre.

## Contrôles automatiques

- `forge test` : unitaires, fuzz (1 000 tirages par test), invariants (256 suites de 64 appels).
- Slither à chaque fusion, échec sur tout constat de gravité élevée.
- `cargo clippy -D warnings` et `cargo audit` sur le backend.

## Signaler un problème

contact@ascendia-agence.fr
