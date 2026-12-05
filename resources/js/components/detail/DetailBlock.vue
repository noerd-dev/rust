<script setup lang="ts">
import { useSlots } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { useConditions } from '../../composables/useConditions'
import { __ } from '../../runtime/i18n'
import BlockHead from './BlockHead.vue'
import DetailField from './DetailField.vue'
import { HIGHLIGHT_CLASSES, spanClass, type BlockData } from './types'

/**
 * The YAML form grid of one block — head,
 * grid in the theme's spacing and every field (nested `type: block`s
 * recurse). `not-last:mb-8` separates it from custom content after it.
 */
const props = withDefaults(defineProps<{ block: BlockData; nested?: boolean }>(), { nested: false })

const screen = useScreen()
const visible = useConditions(screen)
const slots = useSlots()

// sm:grid-cols-{n} is written out so Tailwind sees every class.
const gridCols: Record<string, string> = {
    '1': 'sm:grid-cols-1',
    '2': 'sm:grid-cols-2',
    '3': 'sm:grid-cols-3',
    '4': 'sm:grid-cols-4',
    '5': 'sm:grid-cols-5',
    '6': 'sm:grid-cols-6',
    '7': 'sm:grid-cols-7',
    '8': 'sm:grid-cols-8',
    '9': 'sm:grid-cols-9',
    '10': 'sm:grid-cols-10',
    '11': 'sm:grid-cols-11',
    '12': 'sm:grid-cols-12',
}

const hasHead = (): boolean =>
    props.block.title !== null || props.block.description !== null || props.block.headerActions.length > 0 || !!slots.blockActions
</script>

<template>
    <div class="not-last:mb-8">
        <BlockHead v-if="hasHead()" :title="block.title" :description="block.description" :header-actions="block.headerActions">
            <template v-if="slots.blockActions" #blockActions><slot name="blockActions" /></template>
        </BlockHead>
        <div
            :data-theme="block.theme !== 'default' ? block.theme : undefined"
            class="grid grid-cols-1"
            :class="[block.gridClasses, gridCols[block.cols] ?? 'sm:grid-cols-12']"
        >
            <template v-for="entry in block.fields" :key="entry.key">
                <div v-if="entry.kind === 'block'" v-show="visible(entry.show)" :class="spanClass(entry.span)">
                    <DetailBlock :block="entry.block" nested />
                </div>
                <div
                    v-else
                    v-show="visible(entry.show)"
                    :class="[spanClass(entry.span), entry.highlighted ? HIGHLIGHT_CLASSES : '']"
                    :data-highlight="entry.highlighted ? '' : undefined"
                >
                    <DetailField :entry="entry" />
                    <p v-if="entry.hasPreviousValue" class="mt-1 text-xs text-gray-500">
                        {{ __('was: :value', { value: entry.previousValue ?? '—' }) }}
                    </p>
                </div>
            </template>
        </div>
    </div>
</template>
