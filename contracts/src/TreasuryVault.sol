// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {ERC20} from "@openzeppelin/contracts/token/ERC20/ERC20.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {ERC4626} from "@openzeppelin/contracts/token/ERC20/extensions/ERC4626.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";
import {AccessControl} from "@openzeppelin/contracts/access/AccessControl.sol";
import {Pausable} from "@openzeppelin/contracts/utils/Pausable.sol";
import {Math} from "@openzeppelin/contracts/utils/math/Math.sol";

/// @title Coffre de trésorerie tokenisée
/// @notice Coffre ERC-4626 sur un stablecoin. Seules les entreprises vérifiées (liste blanche KYC)
///         peuvent déposer et détenir des parts. Le rendement est versé dans le coffre et fait
///         monter le prix de la part.
/// @dev Répartition des pouvoirs :
///      - DEFAULT_ADMIN_ROLE : le TimelockController, et lui seul (plafond, rôles, reprise après pause) ;
///      - GUARDIAN_ROLE : met en pause immédiatement, ne peut pas relancer ;
///      - KYC_ROLE : ajoute ou retire une entreprise de la liste blanche ;
///      - YIELD_ROLE : verse le rendement, plafonné à 0,10 % de l'encours par jour.
contract TreasuryVault is ERC4626, AccessControl, Pausable {
    using SafeERC20 for IERC20;

    bytes32 public constant KYC_ROLE = keccak256("KYC_ROLE");
    bytes32 public constant GUARDIAN_ROLE = keccak256("GUARDIAN_ROLE");
    bytes32 public constant YIELD_ROLE = keccak256("YIELD_ROLE");

    /// @notice Rendement maximal versé en une fois, en points de base de l'encours (10 = 0,10 %).
    uint256 public constant MAX_YIELD_BPS = 10;
    /// @notice Délai minimal entre deux versements de rendement.
    uint256 public constant YIELD_INTERVAL = 1 days;

    uint256 public depositCap;
    uint256 public lastYieldAt;
    mapping(address account => bool allowed) public isAllowed;

    event AllowlistUpdated(address indexed account, bool allowed);
    event DepositCapUpdated(uint256 oldCap, uint256 newCap);
    event YieldDistributed(address indexed from, uint256 amount, uint256 totalAssetsAfter);

    error NotAllowed(address account);
    error ZeroAddress();
    error YieldTooHigh(uint256 amount, uint256 max);
    error YieldTooSoon(uint256 nextAllowed);

    constructor(IERC20 asset_, address timelock, address operator, uint256 depositCap_)
        ERC20("Part de coffre tresorerie", "cTRE")
        ERC4626(asset_)
    {
        if (address(asset_) == address(0) || timelock == address(0) || operator == address(0)) {
            revert ZeroAddress();
        }
        _grantRole(DEFAULT_ADMIN_ROLE, timelock);
        _grantRole(GUARDIAN_ROLE, operator);
        _grantRole(KYC_ROLE, operator);
        _grantRole(YIELD_ROLE, operator);
        depositCap = depositCap_;
        emit DepositCapUpdated(0, depositCap_);
    }

    // ---------------------------------------------------------------- liste blanche

    function setAllowed(address account, bool allowed) external onlyRole(KYC_ROLE) {
        if (account == address(0)) revert ZeroAddress();
        isAllowed[account] = allowed;
        emit AllowlistUpdated(account, allowed);
    }

    // ---------------------------------------------------------------- administration (timelock)

    function setDepositCap(uint256 newCap) external onlyRole(DEFAULT_ADMIN_ROLE) {
        emit DepositCapUpdated(depositCap, newCap);
        depositCap = newCap;
    }

    function pause() external onlyRole(GUARDIAN_ROLE) {
        _pause();
    }

    /// @notice Relancer demande le délai du timelock : une pause ne se lève pas sur un coup de tête.
    function unpause() external onlyRole(DEFAULT_ADMIN_ROLE) {
        _unpause();
    }

    // ---------------------------------------------------------------- rendement

    function distributeYield(uint256 amount) external onlyRole(YIELD_ROLE) whenNotPaused {
        if (lastYieldAt != 0 && block.timestamp < lastYieldAt + YIELD_INTERVAL) {
            revert YieldTooSoon(lastYieldAt + YIELD_INTERVAL);
        }
        uint256 max = (totalAssets() * MAX_YIELD_BPS) / 10_000;
        if (amount == 0 || amount > max) revert YieldTooHigh(amount, max);

        lastYieldAt = block.timestamp;
        IERC20(asset()).safeTransferFrom(msg.sender, address(this), amount);
        emit YieldDistributed(msg.sender, amount, totalAssets());
    }

    // ---------------------------------------------------------------- limites ERC-4626

    function maxDeposit(address receiver) public view override returns (uint256) {
        if (paused() || !isAllowed[receiver]) return 0;
        uint256 assets = totalAssets();
        return assets >= depositCap ? 0 : depositCap - assets;
    }

    function maxMint(address receiver) public view override returns (uint256) {
        uint256 maxAssets = maxDeposit(receiver);
        return maxAssets == 0 ? 0 : _convertToShares(maxAssets, Math.Rounding.Floor);
    }

    function maxWithdraw(address owner) public view override returns (uint256) {
        return paused() ? 0 : super.maxWithdraw(owner);
    }

    function maxRedeem(address owner) public view override returns (uint256) {
        return paused() ? 0 : super.maxRedeem(owner);
    }

    // ---------------------------------------------------------------- crochets internes

    /// @dev Décalage de 6 décimales : rend l'attaque par inflation du prix de la part non rentable.
    function _decimalsOffset() internal pure override returns (uint8) {
        return 6;
    }

    /// @dev Celui qui apporte les fonds doit aussi être vérifié, pas seulement le bénéficiaire.
    function _deposit(address caller, address receiver, uint256 assets, uint256 shares) internal override {
        if (!isAllowed[caller]) revert NotAllowed(caller);
        super._deposit(caller, receiver, assets, shares);
    }

    /// @dev Les fonds sortent vers le détenteur lui-même ou vers une entreprise vérifiée.
    ///      Une entreprise retirée de la liste peut donc encore récupérer ses fonds, chez elle.
    function _withdraw(address caller, address receiver, address owner, uint256 assets, uint256 shares)
        internal
        override
    {
        if (receiver != owner && !isAllowed[receiver]) revert NotAllowed(receiver);
        super._withdraw(caller, receiver, owner, assets, shares);
    }

    /// @dev Les parts ne circulent qu'entre entreprises vérifiées, et rien ne bouge pendant une pause.
    function _update(address from, address to, uint256 value) internal override {
        _requireNotPaused();
        if (from != address(0) && to != address(0)) {
            if (!isAllowed[from]) revert NotAllowed(from);
            if (!isAllowed[to]) revert NotAllowed(to);
        }
        super._update(from, to, value);
    }
}
