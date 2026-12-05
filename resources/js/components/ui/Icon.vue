<script setup lang="ts">
import { computed } from 'vue'
import { icons } from '../../runtime/registry'
import { parseIconName, resolveHeroicon } from './heroicons'

/**
 * A heroicon by name; `variant` or the boolean `solid` / `mini` / `micro` pick the set.
 * A namespaced name (`customer::icons.app`) resolves from the icon registry.
 */
const props = withDefaults(
    defineProps<{
        name: string | null | undefined
        variant?: string | null
        solid?: boolean
        mini?: boolean
        micro?: boolean
    }>(),
    { variant: null, solid: false, mini: false, micro: false },
)

const component = computed(() => {
    if (!props.name) {
        return null
    }

    if (icons.has(props.name)) {
        return icons.get(props.name) ?? null
    }

    const variant = props.variant ?? (props.mini ? 'mini' : props.micro ? 'micro' : props.solid ? 'solid' : null)
    const parsed = parseIconName(props.name)

    return parsed ? resolveHeroicon(parsed.name, variant ?? parsed.variant) : null
})
</script>

<template>
    <component :is="component" v-if="component" aria-hidden="true" data-slot="icon" />
</template>
