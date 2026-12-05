<script setup lang="ts">
import { computed } from 'vue'
import { resolveHeroicon } from '../ui/heroicons'
import type { ListPreviewData } from './types'

/**
 * The picture of a `preview` column (list/preview): an image, or a coloured
 * tile with a heroicon and a short label. `card` = the top of a grid card,
 * `cell` = a small square in a table cell. The image is cropped from its top
 * edge: a document thumbnail shows its head, never its middle.
 */
const props = withDefaults(defineProps<{ preview: ListPreviewData; size?: 'card' | 'cell' }>(), { size: 'cell' })

const isCard = computed(() => props.size === 'card')
const icon = computed(() => resolveHeroicon(props.preview.icon, 'outline'))
</script>

<template>
    <img
        v-if="preview.url"
        :src="preview.url"
        :alt="preview.label"
        loading="lazy"
        :class="['object-cover object-top', isCard ? 'aspect-[4/3] w-full rounded-md bg-gray-50' : 'h-10 w-10 rounded']"
    />
    <div
        v-else
        :class="[
            'flex shrink-0 flex-col items-center justify-center',
            isCard ? 'aspect-[4/3] w-full gap-2 rounded-md' : 'h-10 w-10 rounded',
            preview.class,
        ]"
    >
        <component :is="icon" v-if="icon" :class="isCard ? 'h-12 w-12' : 'h-5 w-5'" stroke-width="1.5" />
        <span v-if="isCard && preview.label !== ''" class="text-xs font-semibold tracking-wide uppercase">{{ preview.label }}</span>
    </div>
</template>
