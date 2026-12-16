import { Actions } from "@/components/Actions";
import { Dashboard } from "@/components/Dashboard";
import { Events } from "@/components/Events";
import { config } from "@/lib/config";

const devis = `mailto:${config.contact}?subject=${encodeURIComponent("Demande de devis : projet blockchain")}`;

export default function Home() {
  return (
    <>
      <div className="bandeau">Réseau de test Sepolia : les jetons utilisés ici n&apos;ont aucune valeur.</div>

      <header className="hero">
        <div className="page">
          <p className="tag">Projet personnel, en ligne sur réseau de test</p>
          <h1>Coffre de trésorerie tokenisée</h1>
          <p className="sous">
            Une entreprise vérifiée dépose un stablecoin, reçoit des parts du coffre et voit leur valeur monter avec le
            rendement. Smart contracts Solidity, indexeur Rust, tableau de bord Next.js.
          </p>
          <div className="cta">
            <a className="bouton" href={devis}>
              Demander un devis
            </a>
            <a className="lien-clair" href={config.github}>
              Voir le code source sur GitHub
            </a>
          </div>
        </div>
      </header>

      <main>
        <section className="page">
          <h2>Le coffre en direct</h2>
          <p className="chapo">Lu directement sur la blockchain, rafraîchi toutes les 20 secondes.</p>
          <Dashboard />
        </section>

        <section className="page">
          <h2>Essayer</h2>
          <p className="chapo">
            Avec un portefeuille comme MetaMask sur Sepolia : obtenir des jetons de test, déposer, retirer.
          </p>
          <Actions />
        </section>

        <section className="page">
          <h2>Dernières opérations</h2>
          <p className="chapo">Servies par l&apos;API de l&apos;indexeur Rust quand elle répond, sinon lues sur la chaîne.</p>
          <Events />
        </section>

        <section className="page">
          <h2>Comment c&apos;est construit</h2>
          <div className="grille-3">
            <article className="carte">
              <h3>Smart contracts Solidity</h3>
              <ul>
                <li>Coffre ERC-4626 (OpenZeppelin 5) sur un stablecoin à 6 décimales</li>
                <li>Liste blanche KYC : seules les entreprises vérifiées déposent et détiennent des parts</li>
                <li>Administration derrière un timelock, pause immédiate par un gardien</li>
                <li>Rendement plafonné à 0,10 % de l&apos;encours par jour</li>
                <li>Tests unitaires, fuzz et invariants avec Foundry, analyse Slither</li>
              </ul>
            </article>
            <article className="carte">
              <h3>Indexeur et API en Rust</h3>
              <ul>
                <li>tokio et axum, base SQLite</li>
                <li>N&apos;indexe que les blocs confirmés, reprend après un arrêt</li>
                <li>Détecte les réorganisations de la chaîne et revient en arrière</li>
                <li>Insertion idempotente : rejouer un bloc ne crée pas de doublon</li>
                <li>Image Docker sans shell, construite par la CI</li>
              </ul>
            </article>
            <article className="carte">
              <h3>Tableau de bord Next.js</h3>
              <ul>
                <li>TypeScript strict, wagmi et viem</li>
                <li>Approbation puis dépôt, retrait, robinet de test</li>
                <li>Prix de la part calculé avec la formule exacte du contrat</li>
                <li>Documentation d&apos;installation, de déploiement et de sécurité dans le dépôt</li>
              </ul>
            </article>
          </div>
        </section>
      </main>

      <footer className="pied">
        <div className="page">
          <p>
            <b>Michael Sibony</b>, développeur freelance à Paris, <a href="tel:+33695733276">06 95 73 32 76</a>,{" "}
            <a href={`mailto:${config.contact}`}>{config.contact}</a>
          </p>
          <p className="petit">
            Projet personnel de démonstration, sur réseau de test. Code sous licence MIT :{" "}
            <a href={config.github}>github.com/michael-sibony/coffre-tresorerie</a>
          </p>
        </div>
      </footer>
    </>
  );
}
