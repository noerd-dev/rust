<script setup lang="ts">
import NoerdList from '../components/list/NoerdList.vue'
import { useScreen } from '../composables/useScreen'
import { __ } from '../runtime/i18n'

/**
 * `noerd::setup-collections-list`: the entries of one setup collection, or a
 * hint while no collection is selected.
 */
const screen = useScreen()
</script>

<template>
    <NoerdList :show-list="!!screen.state.collectionKey">
        <div v-if="!screen.state.collectionKey" class="text-center py-8">
            <p class="text-gray-500">{{ __('Please select a collection') }}</p>
        </div>
    </NoerdList>
</template>
