# Architecture

```
 Navigateur (Next.js, wagmi, viem)
   │  lectures : encours, prix de la part, soldes            ┌──────────────────────────┐
   │  écritures : robinet, approbation, dépôt, retrait  ───▶ │  Sepolia                 │
   │                                                         │  TestEuro (tEUR)         │
   │  dernières opérations                                   │  TreasuryVault (ERC-4626)│
   ▼                                                         │  TimelockController      │
 API Rust (axum)  ◀── SQLite ◀── Indexeur Rust ◀── eth_getLogs, eth_call ─┘
```

## Contrats

- `TestEuro` : ERC-20 à 6 décimales, robinet public plafonné (10 000 tEUR par adresse et par jour, plafond total), émission réservée au rôle `MINTER_ROLE`.
- `TreasuryVault` : coffre ERC-4626 d'OpenZeppelin 5.
  - `maxDeposit` et `maxMint` renvoient 0 si le coffre est en pause, si le bénéficiaire n'est pas sur la liste blanche ou si le plafond est atteint : les fonctions standard `deposit` et `mint` refusent donc d'elles-mêmes.
  - `_deposit` vérifie aussi celui qui apporte les fonds.
  - `_withdraw` n'envoie les fonds qu'au détenteur ou à une entreprise vérifiée.
  - `_update` bloque tout mouvement de parts pendant une pause et entre adresses non vérifiées.
  - `distributeYield` transfère du stablecoin dans le coffre : l'encours monte, le nombre de parts ne bouge pas, le prix de la part monte.
- `TimelockController` d'OpenZeppelin, seul détenteur de `DEFAULT_ADMIN_ROLE`.

## Indexeur Rust

Une boucle :

1. lit le dernier bloc et calcule le dernier bloc confirmé (`tête - CONFIRMATIONS`) ;
2. vérifie que le hash du dernier bloc indexé n'a pas changé ; sinon il revient de `REWIND_DEPTH` blocs, efface ce qui a été indexé après et repart ;
3. lit les journaux du coffre (`Deposit`, `Withdraw`, `YieldDistributed`, `Transfer`) par tranches de `BATCH_BLOCKS` blocs ;
4. écrit les événements et le nouveau point de reprise dans la même transaction SQLite : un arrêt au milieu ne laisse jamais la base à moitié à jour ;
5. lit l'état du coffre (`totalAssets`, `totalSupply`, décimales) par `eth_call` et le garde pour l'API.

Les insertions sont idempotentes (clé primaire `hash de transaction + index du journal`).

## API

| Route | Réponse |
|---|---|
| `GET /health` | statut et dernier bloc indexé |
| `GET /vault` | encours, parts émises, prix de la part, nombre d'opérations et de déposants |
| `GET /events?limit=20` | dernières opérations (dépôt, retrait, rendement) |
| `GET /positions/{adresse}` | parts détenues (calculées depuis les transferts), valeur estimée, opérations |

Le prix de la part est calculé avec la formule exacte du contrat : `parts x (encours + 1) / (parts émises + 10^décalage)`, arrondi inférieur.

## Site

- Les chiffres du tableau de bord sont lus directement sur la chaîne.
- La liste des opérations vient de l'API Rust quand `NEXT_PUBLIC_API_URL` est réglé et répond, sinon d'une lecture directe des journaux.
- Les adresses des contrats sont dans `web/src/config/deployment.json`, mis à jour après chaque déploiement.
