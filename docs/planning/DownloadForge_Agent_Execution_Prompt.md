# Phase task checklist

1. Read [AGENTS.md](../../AGENTS.md). Identify the requested scope and the relevant
   [master plan](DownloadForge_Master_Implementation_Plan.md) task IDs. Review the
   [phase reports](../reviews/) for work already completed.
2. Check the working tree, load the relevant skills and query Graphify. Follow the
   [architecture decisions](../decisions/) applicable to the affected platforms.
3. Reproduce the issue or describe the acceptance test. Make the smallest coherent
   change, preserving unrelated work and existing public interfaces.
4. Run the [verification commands](../agent-setup.md) and the affected platform tests.
   Validate failure and recovery paths as well as success. Refresh Graphify.
5. Review the diff for generated files and secrets. Report what changed, tests run,
   unresolved issues and platform coverage. Respect the user's commit and publishing scope.
