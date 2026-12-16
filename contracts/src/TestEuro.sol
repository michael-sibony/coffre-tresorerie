// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {ERC20} from "@openzeppelin/contracts/token/ERC20/ERC20.sol";
import {AccessControl} from "@openzeppelin/contracts/access/AccessControl.sol";

/// @title Euro de test (tEUR)
/// @notice Stablecoin fictif à 6 décimales, réservé au réseau de test. Il n'a aucune valeur.
/// @dev Le robinet public est plafonné par adresse (une fois par jour) et au total.
contract TestEuro is ERC20, AccessControl {
    bytes32 public constant MINTER_ROLE = keccak256("MINTER_ROLE");

    uint256 public constant FAUCET_AMOUNT = 10_000e6;
    uint256 public constant FAUCET_COOLDOWN = 1 days;

    /// @notice Quantité maximale que le robinet peut distribuer au total.
    uint256 public immutable faucetCap;
    uint256 public faucetDistributed;
    mapping(address account => uint256 timestamp) public lastFaucet;

    event FaucetUsed(address indexed to, uint256 amount);

    error FaucetCooldown(uint256 nextAllowed);
    error FaucetExhausted();

    constructor(address admin, uint256 faucetCap_) ERC20("Euro de test", "tEUR") {
        _grantRole(DEFAULT_ADMIN_ROLE, admin);
        _grantRole(MINTER_ROLE, admin);
        faucetCap = faucetCap_;
    }

    function decimals() public pure override returns (uint8) {
        return 6;
    }

    /// @notice Donne 10 000 tEUR à l'appelant, au plus une fois toutes les 24 heures.
    function faucet() external {
        uint256 last = lastFaucet[msg.sender];
        if (last != 0 && block.timestamp < last + FAUCET_COOLDOWN) {
            revert FaucetCooldown(last + FAUCET_COOLDOWN);
        }
        if (faucetDistributed + FAUCET_AMOUNT > faucetCap) revert FaucetExhausted();

        lastFaucet[msg.sender] = block.timestamp;
        faucetDistributed += FAUCET_AMOUNT;
        _mint(msg.sender, FAUCET_AMOUNT);
        emit FaucetUsed(msg.sender, FAUCET_AMOUNT);
    }

    function mint(address to, uint256 amount) external onlyRole(MINTER_ROLE) {
        _mint(to, amount);
    }
}
