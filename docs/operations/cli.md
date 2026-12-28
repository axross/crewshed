---
type: Guide
title: "crewshed-core documentation routes"
description: "Published section names and their current pages in the crewshed-core documentation."
---

<a id="cli"></a>

# crewshed-core documentation routes

[crewshed-core documentation](../core/index.md)

## Running It

[crewshed-core entry points](../core/entry-points.md#running-it)

## Profiles

[Host profiles and JSON validation](../core/json-validation.md#profiles)

### New Rules

[Host profiles and JSON validation](../core/json-validation.md#new-rules)

### Migrations

[Host profiles and JSON validation](../core/json-validation.md#migrations)

### Labels

[Host profiles and JSON validation](../core/json-validation.md#labels)

### The Checkout Rule

[Host profiles and JSON validation](../core/json-validation.md#the-checkout-rule)

## Validation Rules

[Host profiles and JSON validation](../core/json-validation.md#validation-rules)

### Error Order

[Host profiles and JSON validation](../core/json-validation.md#error-order)

### Behaviour That Is Easy to Miss

[Host profiles and JSON validation](../core/json-validation.md#behaviour-that-is-easy-to-miss)

### Inputs the Fixtures Pin

[Host profiles and JSON validation](../core/json-validation.md#inputs-the-fixtures-pin)

## The TOML Configuration

[TOML configuration and edits](../core/toml-configuration.md#the-toml-configuration)

### Schema Version 1

[TOML configuration and edits](../core/toml-configuration.md#schema-version-1)

### Extending the Schema

[TOML configuration and edits](../core/toml-configuration.md#extending-the-schema)

### TOML Problems

[TOML configuration and edits](../core/toml-configuration.md#toml-problems)

### One Rule Set, Two Readers

[TOML configuration and edits](../core/toml-configuration.md#one-rule-set-two-readers)

### Converting a JSON Configuration

[TOML configuration and edits](../core/toml-configuration.md#converting-a-json-configuration)

### Changing the File

[TOML configuration and edits](../core/toml-configuration.md#changing-the-file)

## The Runtime Layer

[Pool runtime and slot cycle](../core/pool-runtime.md#the-runtime-layer)

### Backend

[Docker backend contract](../core/docker-backend.md#backend)

### Runtime Seam

[Pool runtime and slot cycle](../core/pool-runtime.md#runtime-seam)

### Tart Backend

[Tart runtime and golden VM provisioning](../core/tart-backend.md#tart-backend)

### The VM Shim

[Tart runtime and golden VM provisioning](../core/tart-backend.md#the-vm-shim)

### Host Prerequisites

[Tart runtime and golden VM provisioning](../core/tart-backend.md#host-prerequisites)

### Golden VM Provisioning

[Tart runtime and golden VM provisioning](../core/tart-backend.md#golden-vm-provisioning)

### CPU Placement

[Pool runtime and slot cycle](../core/pool-runtime.md#cpu-placement)

### Registration

[Pool runtime and slot cycle](../core/pool-runtime.md#registration)

### Names and the Slot Loop

[Pool runtime and slot cycle](../core/pool-runtime.md#names-and-the-slot-loop)

### What the Tests Cover

[Pool runtime and slot cycle](../core/pool-runtime.md#what-the-tests-cover)

### Signal Source

[Mac sleep and network signals](../core/mac-signals.md#signal-source)

#### Wiring the Signals into the Instance

[Mac sleep and network signals](../core/mac-signals.md#wiring-the-signals-into-the-instance)

## The Instance Layer

[Foreground instance ownership](../core/foreground-instance.md#the-instance-layer)

### Instance State

[Foreground instance ownership](../core/foreground-instance.md#instance-state)

### Single-Instance Lock

[Foreground instance ownership](../core/foreground-instance.md#single-instance-lock)

### Control Channel

[Foreground instance ownership](../core/foreground-instance.md#control-channel)

### Roots and Private Files

[Foreground instance ownership](../core/foreground-instance.md#roots-and-private-files)

### What the Instance Tests Cover

[Foreground instance ownership](../core/foreground-instance.md#what-the-instance-tests-cover)

## The Agent

[Resident agent and state transitions](../core/resident-agent.md#the-agent)

### Agent State

[Resident agent and state transitions](../core/resident-agent.md#agent-state)

#### The Agent's Configuration

[Resident agent and state transitions](../core/resident-agent.md#the-agents-configuration)

### The Agent's Signals

[Agent lifecycle and update drain](../core/agent-lifecycle.md#the-agents-signals)

### The Update Drain

[Agent lifecycle and update drain](../core/agent-lifecycle.md#the-update-drain)

### The Token Store

[Host token store](../core/token-store.md#the-token-store)

### Protocol Version 2

[Agent protocol version 2 and snapshots](../core/agent-protocol.md#protocol-version-2)

### Version Rules

[Agent protocol version 2 and snapshots](../core/agent-protocol.md#version-rules)

### Editing the Configuration

[Configuration editing protocol](../core/config-protocol.md#editing-the-configuration)

### The Snapshot

[Agent protocol version 2 and snapshots](../core/agent-protocol.md#the-snapshot)

### GitHub Status

[GitHub status polling](../core/github-status.md#github-status)

### What the Agent Tests Cover

[Resident agent and state transitions](../core/resident-agent.md#what-the-agent-tests-cover)

## The Image Contract

[Runner image compatibility and freshness](../core/runner-images.md#the-image-contract)

### Labels

[Runner image compatibility and freshness](../core/runner-images.md#labels)

### The Image Check

[Runner image compatibility and freshness](../core/runner-images.md#the-image-check)

### Freshness

[Runner image compatibility and freshness](../core/runner-images.md#freshness)

## macOS VM Pools

[macOS VM pools and capacity](../core/macos-pools.md#macos-vm-pools)

### Defaults and Minimums

[macOS VM pools and capacity](../core/macos-pools.md#defaults-and-minimums)

### Migration

[macOS VM pools and capacity](../core/macos-pools.md#migration)

### The Runner Record

[macOS VM pools and capacity](../core/macos-pools.md#the-runner-record)

### The Base Record

[macOS VM pools and capacity](../core/macos-pools.md#the-base-record)

### VM Names

[macOS VM pools and capacity](../core/macos-pools.md#vm-names)

### The Two-VM Count

[macOS VM pools and capacity](../core/macos-pools.md#the-two-vm-count)

### The Golden macOS VM Build

[macOS VM pools and capacity](../core/macos-pools.md#the-golden-macos-vm-build)

### The macOS Job VM

[macOS VM pools and capacity](../core/macos-pools.md#the-macos-job-vm)

### macOS Status

[macOS VM pools and capacity](../core/macos-pools.md#macos-status)

## Running a Host

[Foreground host entry points](../core/foreground-commands.md#running-a-host)

### Start

[Foreground host entry points](../core/foreground-commands.md#start)

### The Clients

[Foreground host entry points](../core/foreground-commands.md#the-clients)

### Stopping

[Foreground host entry points](../core/foreground-commands.md#stopping)

### Diagnostics

[Diagnostic jobs and retained evidence](../core/diagnostics.md#diagnostics)

### Build

[Building the host image or golden VM](../core/build-images.md#build)

#### The Golden VM Build

[Building the host image or golden VM](../core/build-images.md#the-golden-vm-build)

### The Log

[Foreground host entry points](../core/foreground-commands.md#the-log)

### Containment

[Foreground host entry points](../core/foreground-commands.md#containment)

### Console Close on Windows

[Foreground host entry points](../core/foreground-commands.md#console-close-on-windows)

### What the Command Tests Cover

[Foreground host entry points](../core/foreground-commands.md#what-the-command-tests-cover)

## Fixtures and Tests

[Configuration fixtures and expectations](../core/configuration-fixtures.md#fixtures-and-tests)

### TOML Fixtures

[Configuration fixtures and expectations](../core/configuration-fixtures.md#toml-fixtures)

## Toolchain and Gates

[Checking the Rust toolchain and workspaces](../core/toolchain.md#toolchain-and-gates)

## The App Workspace

[Checking the Rust toolchain and workspaces](../core/toolchain.md#the-app-workspace)

## Releases

[Release artifacts and workflow boundaries](../core/release-artifacts.md#releases)

### Installers

[Release artifacts and workflow boundaries](../core/release-artifacts.md#installers)

### The Dry Run and the Release Workflow

[Release artifacts and workflow boundaries](../core/release-artifacts.md#the-dry-run-and-the-release-workflow)

### The Last Command-Line Release

[Release artifacts and workflow boundaries](../core/release-artifacts.md#the-last-command-line-release)

### Signing in the Release Run

[Release signing identities](../core/signing.md#signing-in-the-release-run)

### The Signing Contracts

[Release signing identities](../core/signing.md#the-signing-contracts)

### Reading a Signature

[Release signing identities](../core/signing.md#reading-a-signature)

### Extending the Release Workflows

[Release workflow extension contracts](../core/release-extensions.md#extending-the-release-workflows)

#### Release Sets and Job Dependencies

[Release workflow extension contracts](../core/release-extensions.md#release-sets-and-job-dependencies)

#### W1's Installer Pull Request

[Release workflow extension contracts](../core/release-extensions.md#w1s-installer-pull-request)

#### The Restoration Point and Documents Through the Gap

[Release workflow extension contracts](../core/release-extensions.md#the-restoration-point-and-documents-through-the-gap)

#### M2's Disk-Image Pull Request

[Release workflow extension contracts](../core/release-extensions.md#m2s-disk-image-pull-request)

#### W4's Feed Pull Request and M4's Archive

[Release workflow extension contracts](../core/release-extensions.md#w4s-feed-pull-request-and-m4s-archive)

#### Extending the Shape Check

[Release workflow extension contracts](../core/release-extensions.md#extending-the-shape-check)

### What the Release Tests Cover

[Release artifacts and workflow boundaries](../core/release-artifacts.md#what-the-release-tests-cover)

## Installing, Updating and Rolling Back

[Installing the Windows app MSI](../core/install-on-windows.md#installing-updating-and-rolling-back)

### Installing

[Installing the Windows app MSI](../core/install-on-windows.md#installing)

### Checking the Download

[Installing the Windows app MSI](../core/install-on-windows.md#checking-the-download)

### Updating, Repairing, Uninstalling and Rolling Back

[Installing the Windows app MSI](../core/install-on-windows.md#updating-repairing-uninstalling-and-rolling-back)

### What the Install Tests Cover

[Installing the Windows app MSI](../core/install-on-windows.md#what-the-install-tests-cover)

## Dependencies

[Rust dependency selection](../core/dependencies.md#dependencies)

<a id="renaming-the-cli"></a>

## Command names before `crewshed`

[Crewshed host names](../core/host-names.md#renaming-the-cli)
