<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../runtime/i18n'
import { provideFieldContext } from '../ui/context'
import InputLabel from '../ui/InputLabel.vue'
import NoerdScreen from '../NoerdScreen.vue'
import NumberedRow from './NumberedRow.vue'
import { resolveFieldComponent } from './fieldResolver'
import type { FieldEntry } from './types'

/**
 * One field cell of a detail block: the element component of
 * the field's theme, or the nested screen of a screen-kind type (relation
 * fields). An element the theme does not ship renders inside the theme's row
 * chrome (numbered row, compact label column), unlabelled.
 */
const props = defineProps<{ entry: FieldEntry }>()

// The field context: the label reads helpText/translatable/highlighted.
provideFieldContext(computed(() => props.entry.context))

const component = computed(() => (props.entry.renderer === 'include' ? resolveFieldComponent(props.entry) : undefined))

const unlabelledField = computed(() => ({ ...props.entry.field, label: '', helpText: null }))
</script>

<template>
    <NoerdScreen v-if="entry.renderer === 'screen' && entry.child" :payload="entry.child" />
    <NumberedRow v-else-if="entry.chrome === 'numbered'" :field="entry.field" label-top :show-error="false">
        <component :is="component" :field="unlabelledField" :extra="entry.extra" />
    </NumberedRow>
    <div v-else-if="entry.chrome === 'compact'" class="flex items-start gap-2">
        <InputLabel
            :for="entry.name ?? ''"
            :value="__(entry.field.label ?? '')"
            :required="!!entry.field.required"
            :title="__(entry.field.label ?? '')"
            class="w-36 shrink-0 truncate pt-1 pb-0!"
        />
        <div class="min-w-0 flex-1">
            <component :is="component" :field="unlabelledField" :extra="entry.extra" />
        </div>
    </div>
    <component :is="component" v-else :field="entry.field" :extra="entry.extra" />
</template>
