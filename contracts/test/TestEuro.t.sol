// SPDX-License-Identifier: MIT
pragma solidity 0.8.28;

import {Test} from "forge-std/Test.sol";
import {IAccessControl} from "@openzeppelin/contracts/access/IAccessControl.sol";
import {TestEuro} from "../src/TestEuro.sol";

contract TestEuroTest is Test {
    TestEuro internal teur;
    address internal alice = makeAddr("alice");

    function setUp() public {
        vm.warp(1_700_000_000);
        teur = new TestEuro(address(this), 30_000e6);
    }

    function test_SixDecimales() public view {
        assertEq(teur.decimals(), 6);
    }

    function test_RobinetUneFoisParJour() public {
        vm.prank(alice);
        teur.faucet();
        assertEq(teur.balanceOf(alice), 10_000e6);

        vm.prank(alice);
        vm.expectRevert(abi.encodeWithSelector(TestEuro.FaucetCooldown.selector, block.timestamp + 1 days));
        teur.faucet();

        vm.warp(block.timestamp + 1 days);
        vm.prank(alice);
        teur.faucet();
        assertEq(teur.balanceOf(alice), 20_000e6);
    }

    function test_RobinetPlafonneAuTotal() public {
        for (uint256 i; i < 3; ++i) {
            vm.prank(address(uint160(1000 + i)));
            teur.faucet();
        }
        vm.prank(alice);
        vm.expectRevert(TestEuro.FaucetExhausted.selector);
        teur.faucet();
    }

    function test_EmissionReserveeAuRole() public {
        bytes32 minterRole = teur.MINTER_ROLE();
        vm.prank(alice);
        vm.expectRevert(
            abi.encodeWithSelector(IAccessControl.AccessControlUnauthorizedAccount.selector, alice, minterRole)
        );
        teur.mint(alice, 1);
    }
}
