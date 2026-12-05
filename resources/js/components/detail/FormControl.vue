<script setup lang="ts">
import { computed } from 'vue'

/**
 * A bare control styled by the theme's control
 * classes — for hand-written chrome outside the YAML field grid (position
 * tables above all). `type="checkbox"` sits vertically centred in a box of the
 * theme's control height. Further attributes (step, disabled, …) fall through.
 */
defineOptions({ inheritAttrs: false })

const props = withDefaults(
    defineProps<{
        type?: string
        /** The theme's control classes (positionTheme.controlClasses). */
        controlClasses?: string
        /** The control height class of the theme, for checkboxes. */
        textHeight?: string
    }>(),
    { type: 'text', controlClasses: '', textHeight: 'h-10' },
)

const model = defineModel<any>()
const emit = defineEmits<{ change: [event: Event] }>()

const checked = computed({
    get: () => !!model.value,
    set: (value: boolean) => (model.value = value),
})
</script>

<template>
    <select v-if="props.type === 'select'" v-bind="$attrs" v-model="model" :class="controlClasses" @change="emit('change', $event)">
        <slot />
    </select>
    <div v-else-if="props.type === 'checkbox'" class="flex items-center" :class="textHeight">
        <input
            v-bind="$attrs"
            v-model="checked"
            type="checkbox"
            class="text-brand-primary focus:ring-brand-border h-4 w-4 rounded-sm border border-gray-300 disabled:opacity-50"
            @change="emit('change', $event)"
        />
    </div>
    <input v-else v-bind="$attrs" v-model="model" :type="props.type" :class="controlClasses" @change="emit('change', $event)" />
</template>
