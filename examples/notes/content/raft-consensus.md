---
title: Raft Consensus Summary
date: 2026-12-03
summary: Leader election, log replication, and safety invariants in one page.
publish: true
---

Raft decomposes consensus into three independent subproblems: leader election, log replication, and safety. Every server is in one of three states: Leader, Follower, or Candidate.

## Core Invariants

1. Election Safety: at most one leader can be elected in a given term
2. Log Matching: if two logs contain an entry with the same index and term, all preceding entries match
3. State Machine Safety: no two servers apply different commands at the same log index

```bash
# Quick mental model
term++ -> RequestVote -> majority -> AppendEntries heartbeat
```
