"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { parseUnits, type Hash } from "viem";
import {
  useAccount,
  useConnect,
  useDisconnect,
  usePublicClient,
  useReadContracts,
  useSwitchChain,
  useWriteContract,
} from "wagmi";
import { sepolia } from "wagmi/chains";

import { tokenAbi, vaultAbi } from "@/lib/abi";
import { config, isDeployed } from "@/lib/config";
import { amount, shortAddress } from "@/lib/format";

const DECIMALS = 6;

function errorMessage(err: unknown): string {
  const text = err instanceof Error ? err.message : String(err);
  if (/User rejected|denied/i.test(text)) return "Opération annulée dans le portefeuille.";
  if (/FaucetCooldown/.test(text)) return "Robinet déjà utilisé : revenez dans 24 heures.";
  if (/ExceededMaxDeposit|NotAllowed/.test(text)) return "Cette adresse n'est pas sur la liste blanche du coffre.";
  if (/insufficient funds/i.test(text)) return "Pas assez d'ETH Sepolia pour payer les frais de réseau.";
  return text.split("\n")[0] ?? "Erreur inconnue.";
}

export function Actions() {
  const { address, isConnected, chainId } = useAccount();
  const { connect, connectors, isPending: connecting } = useConnect();
  const { disconnect } = useDisconnect();
  const { switchChain } = useSwitchChain();
  const client = usePublicClient();
  const queryClient = useQueryClient();
  const { writeContractAsync } = useWriteContract();

  const [depositInput, setDepositInput] = useState("1000");
  const [withdrawInput, setWithdrawInput] = useState("500");
  const [status, setStatus] = useState<string>("");
  const [busy, setBusy] = useState(false);

  const user = address ?? "0x0000000000000000000000000000000000000000";
  const { data } = useReadContracts({
    allowFailure: false,
    contracts: [
      { address: config.token, abi: tokenAbi, functionName: "balanceOf", args: [user] },
      { address: config.token, abi: tokenAbi, functionName: "allowance", args: [user, config.vault] },
      { address: config.vault, abi: vaultAbi, functionName: "isAllowed", args: [user] },
      { address: config.vault, abi: vaultAbi, functionName: "maxWithdraw", args: [user] },
      { address: config.vault, abi: vaultAbi, functionName: "maxRedeem", args: [user] },
    ],
    query: { enabled: isDeployed && Boolean(address) },
  });
  const [balance, allowance, allowed, maxWithdraw, maxRedeem] = data ?? [];

  if (!isDeployed) {
    return <div className="carte attente">Les actions s&apos;ouvriront dès que le coffre sera déployé.</div>;
  }

  async function run(label: string, send: () => Promise<Hash>) {
    if (!client) return;
    setBusy(true);
    setStatus(`${label} : confirmez dans votre portefeuille…`);
    try {
      const hash = await send();
      setStatus(`${label} : transaction envoyée, en attente de confirmation…`);
      const receipt = await client.waitForTransactionReceipt({ hash });
      if (receipt.status !== "success") throw new Error("transaction annulée par le contrat");
      setStatus(`${label} : confirmé.`);
      await queryClient.invalidateQueries();
    } catch (err) {
      setStatus(errorMessage(err));
      throw err;
    } finally {
      setBusy(false);
    }
  }

  async function faucet() {
    if (!config.token) return;
    const token = config.token;
    await run("Jetons de test", () => writeContractAsync({ address: token, abi: tokenAbi, functionName: "faucet" })).catch(
      () => undefined,
    );
  }

  async function deposit() {
    if (!address || !config.vault || !config.token) return;
    const vault = config.vault;
    const token = config.token;
    let assets: bigint;
    try {
      assets = parseUnits(depositInput, DECIMALS);
    } catch {
      setStatus("Montant invalide.");
      return;
    }
    if (assets <= 0n) return setStatus("Montant invalide.");
    try {
      if ((allowance ?? 0n) < assets) {
        await run("Autorisation", () =>
          writeContractAsync({ address: token, abi: tokenAbi, functionName: "approve", args: [vault, assets] }),
        );
      }
      await run("Dépôt", () =>
        writeContractAsync({ address: vault, abi: vaultAbi, functionName: "deposit", args: [assets, address] }),
      );
    } catch {
      // message déjà affiché
    }
  }

  async function withdraw(all: boolean) {
    if (!address || !config.vault) return;
    const vault = config.vault;
    try {
      if (all) {
        const shares = maxRedeem ?? 0n;
        if (shares === 0n) return setStatus("Aucune part à retirer.");
        await run("Retrait", () =>
          writeContractAsync({ address: vault, abi: vaultAbi, functionName: "redeem", args: [shares, address, address] }),
        );
      } else {
        const assets = parseUnits(withdrawInput, DECIMALS);
        await run("Retrait", () =>
          writeContractAsync({ address: vault, abi: vaultAbi, functionName: "withdraw", args: [assets, address, address] }),
        );
      }
    } catch {
      // message déjà affiché
    }
  }

  if (!isConnected) {
    const connector = connectors[0];
    return (
      <div className="carte">
        <p>Connectez un portefeuille réglé sur le réseau de test Sepolia.</p>
        <button
          className="bouton-sombre"
          disabled={!connector || connecting}
          onClick={() => connector && connect({ connector })}
        >
          {connecting ? "Connexion…" : "Connecter mon portefeuille"}
        </button>
        {!connector && <p className="petit">Aucun portefeuille détecté dans ce navigateur.</p>}
      </div>
    );
  }

  if (chainId !== sepolia.id) {
    return (
      <div className="carte">
        <p>Votre portefeuille n&apos;est pas sur Sepolia.</p>
        <button className="bouton-sombre" onClick={() => switchChain({ chainId: sepolia.id })}>
          Passer sur Sepolia
        </button>
      </div>
    );
  }

  return (
    <div className="carte actions">
      <p>
        Connecté : <b>{shortAddress(user)}</b>{" "}
        <button className="lien" onClick={() => disconnect()}>
          se déconnecter
        </button>
      </p>
      <div className="grille-3">
        <div>
          <h3>1. Jetons de test</h3>
          <p>
            Solde : <b>{amount(balance, DECIMALS)} tEUR</b>
          </p>
          <button className="bouton-sombre" disabled={busy} onClick={faucet}>
            Obtenir 10 000 tEUR
          </button>
        </div>
        <div>
          <h3>2. Déposer</h3>
          {allowed ? (
            <>
              <input
                inputMode="decimal"
                value={depositInput}
                onChange={(e) => setDepositInput(e.target.value)}
                aria-label="Montant à déposer"
              />
              <button className="bouton-sombre" disabled={busy} onClick={deposit}>
                Approuver puis déposer
              </button>
            </>
          ) : (
            <p className="petit">
              Adresse pas encore vérifiée. Comme dans un vrai coffre réglementé, seules les entreprises de la liste
              blanche déposent : demandez l&apos;accès à <a href={`mailto:${config.contact}`}>{config.contact}</a>.
            </p>
          )}
        </div>
        <div>
          <h3>3. Retirer</h3>
          <p>
            Disponible : <b>{amount(maxWithdraw, DECIMALS)} tEUR</b>
          </p>
          <input
            inputMode="decimal"
            value={withdrawInput}
            onChange={(e) => setWithdrawInput(e.target.value)}
            aria-label="Montant à retirer"
          />
          <button className="bouton-sombre" disabled={busy} onClick={() => withdraw(false)}>
            Retirer
          </button>{" "}
          <button className="lien" disabled={busy} onClick={() => withdraw(true)}>
            tout retirer
          </button>
        </div>
      </div>
      {status && <p className="statut">{status}</p>}
    </div>
  );
}
