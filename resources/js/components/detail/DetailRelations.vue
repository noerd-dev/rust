<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../../composables/useScreen'
import NoerdScreen from '../NoerdScreen.vue'
import type { PageProps } from './types'

/**
 * The relation box of a page (`noerd::relation-box`),
 * mounted once the record is saved and has tiles.
 */
const props = withDefaults(defineProps<{ relationBox?: PageProps['relationBox'] }>(), { relationBox: undefined })

const screen = useScreen()
const box = computed(() => (props.relationBox !== undefined ? props.relationBox : ((screen.props.value.relationBox ?? null) as PageProps['relationBox'])))
</script>

<template>
    <NoerdScreen v-if="box" :key="box.key" name="noerd::relation-box" :params="box.params" />
</template>
