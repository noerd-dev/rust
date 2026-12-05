<script setup lang="ts">
import { computed } from 'vue'
import ListControlsPrimary from './ListControlsPrimary.vue'
import ListControlsRegistry from './ListControlsRegistry.vue'
import ListControlsSecondary from './ListControlsSecondary.vue'
import ListSearch from './ListSearch.vue'
import { createListContext, useOptionalListContext } from '../list/context'
import { useScreen } from '../../composables/useScreen'

/**
 * The generic list controls for a list host that brings its OWN header slot
 * (injected by ModalTitle): search, CSV
 * export, the `style: secondary` actions, the registry list actions and the
 * primary YAML buttons in one row. The generic list header renders the same
 * parts itself, spread over its title row and its filter row.
 *
 * A custom header renders next to the list, not inside it, so it builds the
 * list context of its screen when none surrounds it.
 */
const screen = useScreen()
const { list } = useOptionalListContext() ?? createListContext(screen)

const header = computed(() => list.value.header ?? null)
</script>

<template>
    <div v-if="header && header.hasControls" class="flex shrink-0 items-center gap-4">
        <div v-if="header.hasCollapsibleControls" class="flex items-center gap-2">
            <ListSearch v-if="header.search" :shortcut="header.search" />
            <ListControlsSecondary :csv="header.csv" :actions="header.secondary" />
        </div>

        <ListControlsRegistry :actions="header.registry" />

        <ListControlsPrimary :actions="header.primary" />
    </div>
</template>
