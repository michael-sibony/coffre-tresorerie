import { formatUnits } from "viem";

const nf = (digits: number) =>
  new Intl.NumberFormat("fr-FR", { minimumFractionDigits: digits, maximumFractionDigits: digits });

/** 25020000000n avec 6 décimales donne « 25 020,00 ». */
export function amount(value: bigint | undefined, decimals: number, digits = 2): string {
  if (value === undefined) return "…";
  return nf(digits).format(Number(formatUnits(value, decimals)));
}

export function shortAddress(a: string): string {
  return `${a.slice(0, 6)}…${a.slice(-4)}`;
}

/** Valeur d'une part en actif, formule d'OpenZeppelin : 10^d x (encours + 1) / (parts + 10^décalage). */
export function sharePrice(totalAssets: bigint, totalSupply: bigint, assetDecimals: number, shareDecimals: number): bigint {
  const offset = BigInt(shareDecimals - assetDecimals);
  return (10n ** BigInt(shareDecimals) * (totalAssets + 1n)) / (totalSupply + 10n ** offset);
}
