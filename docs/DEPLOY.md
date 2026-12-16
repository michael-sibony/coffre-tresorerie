# Déploiement

## Contrats sur Sepolia

Le déploiement passe par GitHub Actions : la clé ne quitte jamais les secrets du dépôt.

1. Créer une clé dédiée au réseau de test (`cast wallet new`), la créditer en ETH Sepolia avec un robinet.
2. L'enregistrer comme secret du dépôt : `gh secret set DEPLOYER_PRIVATE_KEY`.
3. Lancer : `gh workflow run deploy-sepolia.yml` (délai du timelock réglable, 1 heure par défaut sur le réseau de test).

Le workflow :

- rejoue tous les tests avant d'envoyer quoi que ce soit ;
- déploie `TestEuro`, le `TimelockController` et `TreasuryVault`, puis amorce le coffre (liste blanche de l'opérateur, premier dépôt de 25 000 tEUR, premier rendement de 20 tEUR) ;
- publie le code source sur Sourcify ;
- enregistre les adresses dans `contracts/deployments/11155111.json`.

Ensuite, recopier ce fichier dans `web/src/config/deployment.json` et redéployer le site.

## En production (ce qui change)

- Le proposant et l'exécutant du timelock sont un portefeuille multisignature (par exemple 2 signatures sur 3), jamais une clé seule.
- Délai du timelock de 48 heures au moins.
- Les rôles `GUARDIAN_ROLE`, `KYC_ROLE` et `YIELD_ROLE` sont séparés entre personnes ou services différents.
- Le stablecoin de test est remplacé par le vrai stablecoin (EURC, USDC) : le robinet disparaît.
- Audit externe des contrats avant la mise en ligne.

## API Rust

L'image est construite par la CI et publiée sur `ghcr.io/michael-sibony/coffre-indexeur:latest`.

```bash
docker run -d --name coffre-indexeur --restart unless-stopped \
  -p 127.0.0.1:8080:8080 \
  -v coffre-data:/app/data \
  -e RPC_URL=https://ethereum-sepolia-rpc.publicnode.com \
  -e VAULT_ADDRESS=0x... -e START_BLOCK=... \
  --memory 128m --cpus 0.5 \
  ghcr.io/michael-sibony/coffre-indexeur:latest
```

Exposer ensuite le port derrière un proxy HTTPS (Caddy, Nginx) sur un sous-domaine, et régler `NEXT_PUBLIC_API_URL` sur Vercel. L'API est en lecture seule et n'a besoin d'aucun secret.

## Site sur Vercel

```bash
cd web
vercel deploy --prod
```

Variables facultatives : `NEXT_PUBLIC_RPC_URL` (nœud RPC), `NEXT_PUBLIC_API_URL` (API de l'indexeur).

## Retour arrière

- Site : `vercel rollback` vers le déploiement précédent.
- API : relancer l'image précédente (étiquette par commit) ; la base se reconstruit seule depuis `START_BLOCK` si on la supprime.
- Contrats : pas de mise à jour du code sur place (pas de proxy). En cas d'incident, le gardien met le coffre en pause, puis un nouveau coffre est déployé et les entreprises retirent leurs fonds de l'ancien après la reprise votée par le timelock.
