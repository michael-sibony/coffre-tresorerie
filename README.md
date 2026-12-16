# Coffre de trésorerie tokenisée

Projet personnel de démonstration, en ligne sur le réseau de test Sepolia. Une entreprise vérifiée dépose un stablecoin dans un coffre ERC-4626, reçoit des parts, et la valeur de ces parts monte avec le rendement versé dans le coffre.

Le projet couvre toute la chaîne : smart contracts Solidity, indexeur et API en Rust, tableau de bord Next.js, CI, documentation d'installation, de déploiement et de sécurité.

- Site : https://coffre-tresorerie.vercel.app
- Code : https://github.com/michael-sibony/coffre-tresorerie

> Réseau de test uniquement. Le stablecoin `tEUR` est fictif et n'a aucune valeur.

## Ce que fait le coffre

| Rôle | Qui | Pouvoir |
|---|---|---|
| Administrateur | Timelock (délai obligatoire) | plafond de dépôt, rôles, reprise après pause |
| Gardien | opérateur | pause immédiate, sans pouvoir relancer |
| KYC | opérateur | ajoute ou retire une entreprise de la liste blanche |
| Rendement | opérateur | verse le rendement, plafonné à 0,10 % de l'encours par jour |

- Seules les entreprises de la liste blanche déposent, et celui qui paie doit l'être aussi.
- Les parts ne circulent qu'entre entreprises vérifiées.
- Une entreprise retirée de la liste peut encore récupérer ses fonds, mais seulement vers elle-même.
- Décalage de 6 décimales sur les parts : l'attaque par inflation du prix de la part n'est pas rentable (test dédié).

## Organisation du dépôt

```
contracts/   Foundry : TestEuro (stablecoin de test), TreasuryVault (coffre), tests, script de déploiement
backend/     Rust : indexeur des événements et API REST (tokio, axum, SQLite)
web/         Next.js : tableau de bord, dépôt, retrait, robinet de test (wagmi, viem)
docs/        architecture, installation, déploiement, sécurité
```

## Démarrer

```bash
# Contrats
cd contracts && ./deps.sh && forge test

# Backend (avec un nœud local Anvil ou Sepolia)
cd backend && cp .env.example .env && cargo run

# Site
cd web && npm ci && npm run dev
```

Le détail est dans [docs/INSTALL.md](docs/INSTALL.md) et [docs/DEPLOY.md](docs/DEPLOY.md).

## Qualité

- Contrats : tests unitaires, tests de fuzz (1 000 tirages) et invariants (solvabilité, comptabilité fermée, parts égales à la somme des soldes), analyse Slither à chaque fusion.
- Backend : `cargo fmt`, `clippy -D warnings`, tests unitaires et parcours complets (confirmations, réorganisation, rejeu sans doublon, API), `cargo audit`.
- Site : TypeScript strict, build vérifié par la CI.

La revue de sécurité et le modèle de menace sont dans [docs/SECURITY.md](docs/SECURITY.md).

## Auteur

Michael Sibony, développeur freelance à Paris. Contact : contact@ascendia-agence.fr, 06 95 73 32 76.

Licence MIT.
