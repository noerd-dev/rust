<script setup lang="ts">
import { computed } from 'vue'
import { icons } from '../../runtime/registry'
import Icon from './Icon.vue'

/**
 * A tenant app's icon — `heroicon:variant:name` (e.g.
 * heroicon:outline:academic-cap) or a registered icon component
 * (`noerd::icons.app`, `customer::icons.app`).
 */
const props = defineProps<{ icon: string }>()

const heroicon = computed(() => {
    if (!props.icon.startsWith('heroicon:')) {
        return null
    }
    const parts = props.icon.split(':')

    return { variant: parts[1] || 'outline', name: parts[2] ?? '' }
})

const registered = computed(() => (heroicon.value ? null : (icons.get(props.icon) ?? null)))
</script>

<template>
    <!-- Wrap the heroicon in the same structure as the noerd icons for consistent styling -->
    <div v-if="heroicon" class="my-auto flex-1">
        <Icon :name="heroicon.name" :variant="heroicon.variant" class="mx-auto h-5 w-5" style="stroke-width: 1.5" />
    </div>
    <component :is="registered" v-else-if="registered" />
</template>
