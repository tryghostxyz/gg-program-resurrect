# Anchor IDL Storage and Update Internals

This document explains how Anchor programs store and update their IDL (Interface Definition Language) on-chain. Understanding these internals is essential for building tools that extract historical IDL versions.

## Table of Contents

1. [IDL Account Address Derivation](#idl-account-address-derivation)
2. [IDL Account Structure](#idl-account-structure)
3. [IDL Instructions](#idl-instructions)
4. [Instruction Binary Format](#instruction-binary-format)
5. [Update Patterns](#update-patterns)
6. [Understanding IDL Versions](#understanding-idl-versions)
7. [Compression](#compression)
8. [Historical IDL Extraction](#historical-idl-extraction)
9. [Common Pitfalls](#common-pitfalls)

---

## IDL Account Address Derivation

Anchor derives the IDL account address deterministically from the program ID using a two-step process:

```rust
// Step 1: Find PDA with empty seeds
let (base, _bump) = Pubkey::find_program_address(&[], &program_id);

// Step 2: Create address with seed "anchor:idl"
let idl_address = Pubkey::create_with_seed(&base, "anchor:idl", &program_id)?;
```

**Key points:**
- The IDL account is NOT a PDA - it's created via `create_with_seed`
- The base address IS a PDA (derived with empty seeds from the program)
- This means the IDL account address is fully deterministic given a program ID

**Example:**
```
Program ID: JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4
IDL Account: C88XWfp26heEmDkmfSzeXP7Fd7GQJ2j9dDTUsyiZbUTa
```

---

## IDL Account Structure

The IDL account has a 44-byte header followed by compressed IDL data:

```
┌─────────────────────────────────────────────────────────────┐
│ Offset │ Size   │ Field        │ Description                │
├────────┼────────┼──────────────┼────────────────────────────┤
│ 0      │ 8      │ discriminator│ Account type identifier    │
│ 8      │ 32     │ authority    │ Pubkey that can modify IDL │
│ 40     │ 4      │ data_len     │ Length of compressed data  │
│ 44     │ N      │ data         │ Zlib-compressed IDL JSON   │
└─────────────────────────────────────────────────────────────┘
```

**Total header size: 44 bytes**

The `data_len` field is a little-endian `u32` that specifies exactly how many bytes of compressed data follow the header.

---

## IDL Instructions

Anchor defines a set of instructions for managing IDL accounts. These are NOT part of the program's own instruction set - they're built into the Anchor framework and dispatched separately using a special prefix tag.

### Instruction Variants

| Variant | Value | Description |
|---------|-------|-------------|
| `Create` | 0 | Create a new IDL account (initially empty) |
| `CreateBuffer` | 1 | Create a temporary buffer account for staging |
| `Write` | 2 | Append data to an account (IDL or buffer) |
| `SetBuffer` | 3 | Atomically copy buffer contents to IDL account |
| `SetAuthority` | 4 | Transfer IDL authority to a new pubkey |
| `Close` | 5 | Close the IDL account and recover rent |
| `Resize` | 6 | Resize the IDL account (increase capacity) |

### Instruction Details

#### Create (variant 0)

Creates a new IDL account. **Important:** The Create instruction only allocates the account - it does NOT populate it with IDL data. The data is written via subsequent `Write` instructions.

**Accounts:**
1. `payer` - Pays for account creation
2. `idl` - The IDL account to create
3. `authority` - Will become the IDL authority
4. `system_program`

**Timeline of a Create operation:**
```
Slot N:     Create     → Empty IDL account created
Slot N+1:   Write(1)   → First chunk appended
Slot N+2:   Write(2)   → Second chunk appended
...
Slot N+K:   Write(K)   → Final chunk appended, IDL now complete
```

#### CreateBuffer (variant 1)

Creates a temporary buffer account for staging IDL updates. Buffers are used when you want atomic updates to an existing IDL.

**Accounts:**
1. `payer` - Pays for account creation
2. `buffer` - The buffer account to create
3. `authority` - Buffer authority
4. `system_program`

**Important:** Buffer accounts can be **reused** across multiple IDL updates. A single buffer address may have thousands of transactions spanning many different IDL versions.

#### Write (variant 2)

**Appends** data to an IDL or buffer account. This is an **append-only** operation - there is no offset parameter.

**Accounts:**
1. `target` - IDL or buffer account to write to
2. `authority` - Must sign

**Data payload:**
- `Vec<u8>` - Bytes to append (Borsh-encoded: 4-byte length prefix + raw bytes)

**Critical insight:** Each `Write` instruction appends its payload to the **end** of the existing data. The target account maintains a write pointer that advances with each Write. To reconstruct the full data, you must concatenate all Write payloads in **chronological order** (oldest slot first).

#### SetBuffer (variant 3)

Atomically replaces the IDL account's data with the buffer's contents. This is the key instruction that marks a new IDL "version" when using the buffer pattern.

**Accounts:**
1. `buffer` - Source buffer account (index 0)
2. `idl` - Target IDL account (index 1)
3. `authority` - Must sign

After this instruction, the buffer is typically closed (but not always - buffers can be reused).

#### SetAuthority (variant 4)

Transfers IDL authority to a new pubkey.

**Accounts:**
1. `idl` - The IDL account
2. `authority` - Current authority (signer)
3. `new_authority` - New authority pubkey

#### Close (variant 5)

Closes the IDL account and returns rent to a recipient.

**Accounts:**
1. `idl` - Account to close
2. `authority` - Must sign
3. `recipient` - Receives the rent

#### Resize (variant 6)

Increases the IDL account's capacity.

**Accounts:**
1. `idl` - Account to resize
2. `authority` - Must sign
3. `system_program`

---

## Instruction Binary Format

Anchor IDL instructions use a special prefix to distinguish them from regular program instructions.

### IDL Instruction Tag

All IDL instructions are prefixed with an 8-byte tag:

```rust
const IDL_IX_TAG: u64 = 0x0a69e9a778bcf440;
```

In little-endian byte order: `[0x40, 0xf4, 0xbc, 0x78, 0xa7, 0xe9, 0x69, 0x0a]`

This tag is derived from `sha256("anchor:idl")[..8]` interpreted as a little-endian u64.

### Complete Instruction Layout

```
┌──────────────────────────────────────────────────────────────────┐
│ Offset │ Size │ Field      │ Description                         │
├────────┼──────┼────────────┼─────────────────────────────────────┤
│ 0      │ 8    │ IDL_IX_TAG │ 0x40f4bc78a7e9690a (LE)             │
│ 8      │ 1    │ variant    │ Instruction variant (0-6)           │
│ 9      │ ...  │ args       │ Variant-specific arguments          │
└──────────────────────────────────────────────────────────────────┘
```

### Write Instruction Example

For a `Write` instruction with 1000 bytes of data:

```
Bytes 0-7:   40 f4 bc 78 a7 e9 69 0a   (IDL_IX_TAG)
Byte 8:      02                         (variant = Write)
Bytes 9-12:  e8 03 00 00               (data length = 1000, u32 LE)
Bytes 13+:   [1000 bytes of data]      (the actual payload)
```

The data length is encoded as a Borsh `Vec<u8>`, which is a 4-byte little-endian length prefix followed by the raw bytes.

### Parsing IDL Instructions

```rust
const IDL_IX_TAG_LE: [u8; 8] = [0x40, 0xf4, 0xbc, 0x78, 0xa7, 0xe9, 0x69, 0x0a];

fn parse_idl_instruction(data: &[u8]) -> Option<(u8, &[u8])> {
    if data.len() < 9 {
        return None;
    }
    if data[..8] != IDL_IX_TAG_LE {
        return None;
    }
    let variant = data[8];
    let args = &data[9..];
    Some((variant, args))
}
```

---

## Update Patterns

There are two patterns for creating/updating an IDL:

### Pattern 1: Create + Direct Writes (Initial Creation)

Used when creating a new IDL for the first time:

```
┌─────────────────────────────────────────────────────────────────┐
│ Slot      │ Instruction │ Effect                                │
├───────────┼─────────────┼───────────────────────────────────────┤
│ 357165216 │ Create      │ Empty IDL account created             │
│ 357165222 │ Write       │ Chunk 1 appended to IDL account       │
│ 357165228 │ Write       │ Chunk 2 appended                      │
│ 357165258 │ Write       │ Chunk 3 appended                      │
│ ...       │ ...         │ ...                                   │
│ 357165316 │ Write       │ Final chunk - IDL now complete        │
└─────────────────────────────────────────────────────────────────┘
```

**Key insight:** The Create instruction marks the "version slot", but the actual IDL data comes from Write instructions at **later** slots.

### Pattern 2: Buffer + SetBuffer (Updates)

Used when updating an existing IDL:

```
┌─────────────────────────────────────────────────────────────────┐
│ Slot      │ Instruction    │ Effect                             │
├───────────┼────────────────┼────────────────────────────────────┤
│ 388820350 │ CreateBuffer   │ Buffer account B created           │
│ 388820351 │ Write(B)       │ Chunk 1 appended to buffer         │
│ 388820352 │ Write(B)       │ Chunk 2 appended to buffer         │
│ 388820353 │ Write(B)       │ Chunk 3 appended to buffer         │
│ 388820360 │ SetBuffer(B→I) │ Buffer copied to IDL atomically    │
│ 388820361 │ Close(B)       │ Buffer closed (optional)           │
└─────────────────────────────────────────────────────────────────┘
```

**Key insight:** The SetBuffer instruction marks the "version slot". All Write instructions target the **buffer**, not the IDL account directly.

### Why Use Buffers?

1. **Atomic updates:** The IDL is either fully old or fully new, never partial
2. **Non-blocking:** The main IDL remains readable during the multi-tx upload
3. **Failure recovery:** If upload fails, the original IDL is unchanged

---

## Understanding IDL Versions

A critical concept for historical extraction: **what constitutes an IDL "version"?**

### Version-Defining Operations

Only these operations represent a new IDL version:

| Operation | When it defines a version |
|-----------|--------------------------|
| `Create` | Always - marks initial IDL creation |
| `SetBuffer` | Always - marks an atomic IDL update |

### Non-Version Operations

These do NOT represent new versions on their own:

| Operation | Why not a version |
|-----------|------------------|
| `Write` | Intermediate step - part of a sequence |
| `CreateBuffer` | Buffer creation, not IDL modification |
| `Resize` | Capacity change, not content change |
| `SetAuthority` | Authority change, not content change |
| `Close` | Deletion, not a new version |

### The Write Trap

A common mistake is treating each `Write` transaction as a separate IDL version. This is incorrect because:

1. Writes are **append operations** that build up data incrementally
2. A single IDL update may span **8-10+ Write transactions**
3. Each intermediate Write produces incomplete/invalid data

**Example of incorrect version detection:**
```
Detected "versions" (WRONG):
- 357165216 (Create)
- 357165222 (Write) ← Invalid! Only 1/8 of the data
- 357165228 (Write) ← Invalid! Only 2/8 of the data
- 357165258 (Write) ← Invalid! Only 3/8 of the data
...
```

**Correct version detection:**
```
Actual versions (CORRECT):
- 357165216 (Create) ← First version, data comes from subsequent Writes
```

---

## Compression

IDL data is always stored in **zlib-compressed** format.

### Compression Details

- Algorithm: zlib (RFC 1950)
- Typical compression ratio: 4-6x for JSON
- zlib header: First byte is typically `0x78` (indicates zlib)
  - `0x78 0x9c` - default compression
  - `0x78 0x01` - no compression
  - `0x78 0xda` - best compression

### Decompression in Rust

```rust
use flate2::read::ZlibDecoder;
use std::io::Read;

fn decompress_idl(compressed: &[u8]) -> Result<String> {
    let mut decoder = ZlibDecoder::new(compressed);
    let mut decompressed = String::new();
    decoder.read_to_string(&mut decompressed)?;
    Ok(decompressed)
}
```

### Example Sizes

For a typical program IDL:
- Compressed: ~3,800 bytes
- Decompressed: ~23,500 bytes (JSON)
- Compression ratio: ~6.2x

---

## Historical IDL Extraction

Extracting historical IDL versions requires understanding the transaction history and correctly handling both Create and SetBuffer patterns.

### The Challenge

Helius (and most RPC providers) return **parsed transactions**, not historical account states. You cannot simply fetch "the IDL account at slot X". Instead, you must reconstruct the IDL from the transaction inputs.

### High-Level Algorithm

```
1. Derive IDL account address from program ID
2. Fetch all transactions that touched the IDL account
3. Identify version-defining transactions (Create, SetBuffer only)
4. Sort versions by slot ascending
5. For each version, extract IDL content based on operation type
6. Save each version as {slot}.json
```

### Detailed Extraction Algorithm

```
FOR each version IN versions (sorted by slot ascending):

    IF version.operation == SetBuffer:
        # Buffer-based update
        1. Parse SetBuffer instruction to get buffer address
           - Buffer is at accounts[0], IDL is at accounts[1]
        2. Fetch ALL transactions for that buffer address
        3. Collect all Write instructions targeting the buffer
        4. Sort writes by slot ascending (oldest first)
        5. Concatenate all write payloads
        6. Decompress the result

    ELSE IF version.operation == Create:
        # Direct write to IDL account
        1. Find all Write instructions targeting the IDL account
        2. Filter writes where:
           - slot >= version.slot (Writes come AFTER Create)
           - slot < next_version.slot (don't include writes for next version)
        3. Sort writes by slot ascending
        4. Concatenate all write payloads
        5. Decompress the result
```

### Identifying IDL Instructions

To properly identify IDL instructions:

```rust
const IDL_IX_TAG_LE: [u8; 8] = [0x40, 0xf4, 0xbc, 0x78, 0xa7, 0xe9, 0x69, 0x0a];

const IDL_VARIANT_CREATE: u8 = 0;
const IDL_VARIANT_CREATE_BUFFER: u8 = 1;
const IDL_VARIANT_WRITE: u8 = 2;
const IDL_VARIANT_SET_BUFFER: u8 = 3;

fn classify_idl_instruction(data: &[u8]) -> Option<IdlOperation> {
    if data.len() < 9 {
        return None;
    }
    if data[..8] != IDL_IX_TAG_LE {
        return None;
    }

    match data[8] {
        IDL_VARIANT_CREATE => Some(IdlOperation::Create),
        IDL_VARIANT_WRITE => Some(IdlOperation::Write),
        IDL_VARIANT_SET_BUFFER => Some(IdlOperation::SetBuffer),
        _ => Some(IdlOperation::Other),
    }
}
```

### Extracting Buffer Address from SetBuffer

**Critical:** You must verify the instruction is actually SetBuffer before extracting the buffer:

```rust
fn extract_buffer_from_set_buffer(
    instruction: &Instruction,
    program_id: &Pubkey,
    idl_address: &Pubkey,
) -> Option<Pubkey> {
    // Must be our program
    if instruction.program_id != *program_id {
        return None;
    }

    // MUST verify this is actually SetBuffer (variant 3)
    let variant = parse_idl_instruction_variant(&instruction.data)?;
    if variant != IDL_VARIANT_SET_BUFFER {
        return None;  // Could be Create with IDL at index 1!
    }

    // SetBuffer accounts: [buffer, idl, authority]
    let accounts = &instruction.accounts;
    if accounts.get(1) != Some(idl_address) {
        return None;
    }

    accounts.first().copied()
}
```

### Buffer Reuse Warning

Buffer accounts can be **reused** across multiple IDL updates. A single buffer address may contain transactions from different update sequences.

When reconstructing from a buffer, you must carefully filter Writes:
- Only include Writes that happened **before** the specific SetBuffer
- The buffer may contain data from later updates if reused

### Write Ordering

Writes must be concatenated in **chronological order** (oldest slot first):

```rust
// Sort by slot ascending
writes.sort_by_key(|w| w.slot);

// Concatenate all payloads
let compressed: Vec<u8> = writes
    .iter()
    .flat_map(|w| w.data.clone())
    .collect();

// Decompress
let idl_json = decompress_idl(&compressed)?;
```

---

## Common Pitfalls

### 1. Treating Writes as Versions

**Wrong:** Detecting every Write as a separate IDL version
**Correct:** Only Create and SetBuffer define versions; Writes are intermediate steps

### 2. Assuming Offset-Based Writes

**Wrong:** Treating Write as "write at offset X"
**Correct:** Write always **appends** to the end - there is no offset parameter

### 3. Not Verifying Instruction Variant

**Wrong:** Assuming any instruction with IDL at accounts[1] is SetBuffer
**Correct:** Always check the variant byte (data[8]) before extracting buffer

```rust
// WRONG - matches Create, Write, and other instructions too
if accounts.get(1) == Some(&idl_address) {
    let buffer = accounts[0];  // Could be payer, not buffer!
}

// CORRECT - verify variant first
let variant = data[8];
if variant == IDL_VARIANT_SET_BUFFER && accounts.get(1) == Some(&idl_address) {
    let buffer = accounts[0];  // Actually a buffer
}
```

### 4. Wrong Slot Filtering for Create

**Wrong:** For Create at slot X, looking for Writes with slot <= X
**Correct:** For Create at slot X, look for Writes with slot >= X and < next_version_slot

```rust
// WRONG - misses all the Writes that come AFTER Create
let writes = all_writes.filter(|w| w.slot <= create_slot);

// CORRECT - Writes come after Create, before next version
let writes = all_writes.filter(|w|
    w.slot >= create_slot &&
    w.slot < next_version_slot.unwrap_or(u64::MAX)
);
```

### 5. Wrong Account Order for SetBuffer

**Wrong:** Assuming `[idl, buffer, authority]`
**Correct:** Order is `[buffer, idl, authority]`

### 6. Ignoring Inner Instructions

IDL instructions may appear as inner instructions in CPIs. Always check both top-level and inner instructions:

```rust
for instruction in &transaction.instructions {
    check_instruction(instruction);

    if let Some(inner) = &instruction.inner_instructions {
        for inner_instruction in inner {
            check_instruction(inner_instruction);
        }
    }
}
```

### 7. Not Handling Buffer Reuse

**Wrong:** Fetching all buffer transactions and using all Writes
**Correct:** Only use Writes that happened before the specific SetBuffer

### 8. Forgetting the Vec Length Prefix

Write instruction payload is Borsh-encoded as `Vec<u8>`:
- Bytes 9-12: Length prefix (u32 LE)
- Bytes 13+: Actual data

```rust
// WRONG
let data = &instruction_data[9..];

// CORRECT
let len = u32::from_le_bytes(instruction_data[9..13].try_into()?) as usize;
let data = &instruction_data[13..13 + len];
```

---

## Real-World Example

### Program: pump.fun (6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P)

**IDL Account:** AYgC53tU5BbP2NAnv5nConJxAdpQZctvmZK88pu69xRs

**Version History (13 versions):**

```
Slot       │ Operation  │ Size    │ Notes
───────────┼────────────┼─────────┼─────────────────────────
357165216  │ Create     │ 87 KB   │ Initial IDL (8 Write txs follow)
357804590  │ SetBuffer  │ 92 KB   │ First update
357804868  │ SetBuffer  │ 92 KB   │
358446304  │ SetBuffer  │ 93 KB   │
...        │ ...        │ ...     │
392395487  │ SetBuffer  │ 144 KB  │ Most recent
```

**Initial Creation Sequence (Create at 357165216):**

```
Slot       │ Operation │ Data Size │ Cumulative
───────────┼───────────┼───────────┼───────────
357165216  │ Create    │ 0         │ 0 (empty account)
357165222  │ Write     │ 600       │ 600
357165228  │ Write     │ 600       │ 1200
357165258  │ Write     │ 600       │ 1800
357165264  │ Write     │ 600       │ 2400
357165272  │ Write     │ 600       │ 3000
357165281  │ Write     │ 600       │ 3600
357165309  │ Write     │ 600       │ 4200
357165316  │ Write     │ 339       │ 4539 (complete)
```

After decompression: 87,431 bytes of valid JSON IDL.

---

## References

- [Anchor IDL source code](https://github.com/coral-xyz/anchor/blob/master/lang/syn/src/idl/build.rs)
- [IDL instruction dispatch (historical)](https://github.com/coral-xyz/anchor/blob/63b7177e/lang/attribute/program/src/lib.rs)
- [Solana create_with_seed](https://docs.rs/solana-sdk/latest/solana_sdk/pubkey/struct.Pubkey.html#method.create_with_seed)
- [flate2 crate for zlib](https://docs.rs/flate2/latest/flate2/)
