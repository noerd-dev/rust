<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../../composables/useScreen'
import DetailList from './DetailList.vue'
import type { EmbeddedScreen } from './types'

/** The `lists:` of a detail YAML (saved records only). */
const props = withDefaults(defineProps<{ lists?: EmbeddedScreen[] | null }>(), { lists: null })

const screen = useScreen()
const entries = computed(() => props.lists ?? ((screen.props.value.lists ?? []) as EmbeddedScreen[]))
</script>

<template>
    <DetailList v-for="list in entries" :key="list.key" :list="list" />
</template>
