<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import { useModal } from '../../../composables/useModal'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import Icon from '../../../components/ui/Icon.vue'
import XMark from '../../../components/ui/icons/XMark.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/icon: opens the icon picker modal; the picker writes the choice back. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, errors, screen } = useField(props)
const { modal } = useModal()

const current = computed(() => (typeof model.value === 'string' && model.value !== '' ? model.value : null))

/** Str::headline() */
const headline = computed(() =>
    (current.value ?? '')
        .replace(/[-_]+/g, ' ')
        .replace(/([a-z])([A-Z])/g, '$1 $2')
        .split(' ')
        .filter(Boolean)
        .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
        .join(' '),
)

function openPicker(): void {
    if (!readonly.value) {
        modal('noerd::icon-picker', { context: name.value })
    }
}

function clear(): void {
    void screen.set(name.value, null, { live: true })
}
</script>

<template>
    <div>
        <InputLabel :for="name" :value="__(label)" :required="required" />
        <div class="flex items-center gap-2">
            <button
                type="button"
                class="focus:ring-brand-border flex h-8 items-center gap-2 rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white px-3 text-zinc-700 shadow-xs focus:ring-2 focus:ring-offset-2 focus:outline-none"
                :class="{ 'cursor-pointer hover:bg-gray-50': !readonly }"
                @click="openPicker"
            >
                <template v-if="current">
                    <Icon :name="current" class="h-5 w-5 text-zinc-700" />
                    <span class="text-sm text-zinc-700">{{ headline }}</span>
                </template>
                <span v-else class="text-sm text-zinc-400">{{ __('Select icon') }}</span>
            </button>

            <button
                v-if="current && !readonly"
                type="button"
                :aria-label="__('Clear selection')"
                class="inline-flex h-8 items-center px-2 text-zinc-400 hover:text-zinc-600"
                @click="clear"
            >
                <XMark class="h-5 w-5" />
            </button>
        </div>
        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
