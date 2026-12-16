# Installation

Objectif : qu'un développeur qui découvre le projet le fasse tourner en local en moins d'une heure, sans aucune clé réelle.

## Prérequis

- Git
- Foundry (`forge`, `cast`, `anvil`) : https://book.getfoundry.sh
- Rust stable avec `rustfmt` et `clippy` : https://rustup.rs
- Node.js 22 et npm
- Docker (facultatif, pour l'image de l'API)

## 1. Contrats

```bash
cd contracts
./deps.sh          # OpenZeppelin 5.1.0 et forge-std 1.9.4, versions figées
forge build
forge test         # unitaires, fuzz et invariants
```

Analyse statique (facultative en local, faite par la CI) :

```bash
pip install slither-analyzer
slither . --config-file slither.config.json
```

## 2. Chaîne locale et déploiement local

```bash
anvil                                   # nœud local sur http://127.0.0.1:8545
# Dans un autre terminal, avec la première clé de test affichée par anvil :
export DEPLOYER_PRIVATE_KEY=0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80
forge script script/Deploy.s.sol --rpc-url http://127.0.0.1:8545 --broadcast
cat deployments/31337.json              # adresses du coffre, du stablecoin et du timelock
```

Cette clé est la clé publique de test d'Anvil, connue de tous : elle ne doit jamais servir ailleurs qu'en local.

## 3. Backend Rust

```bash
cd backend
cp .env.example .env
# Dans .env : RPC_URL=http://127.0.0.1:8545, CHAIN_ID=31337, VAULT_ADDRESS et START_BLOCK
# repris de contracts/deployments/31337.json, CONFIRMATIONS=0 en local.
set -a && . ./.env && set +a
cargo run
curl http://127.0.0.1:8080/vault
```

Tests :

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## 4. Site

```bash
cd web
npm ci
# Pour viser la chaîne locale : NEXT_PUBLIC_RPC_URL=http://127.0.0.1:8545
# et les adresses de deployments/31337.json dans src/config/deployment.json.
npm run dev                             # http://localhost:3000
npm run typecheck
```

## Problèmes fréquents

- `forge test` ne trouve pas `@openzeppelin` : lancer `./deps.sh` dans `contracts/`.
- L'API répond 503 sur `/vault` : l'indexeur n'a pas encore lu l'état du coffre, attendre un passage (`POLL_SECONDS`).
- Rien n'est indexé : vérifier `START_BLOCK` (bloc du déploiement) et `CONFIRMATIONS` (mettre 0 sur Anvil).
