<script setup lang="ts">
import { computed, ref } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import { onClickOutside } from '../../../composables/onClickOutside'
import { hasId, normalizeId, withoutId, type RecordId } from '../../../composables/form-values'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import Button from '../../../components/ui/Button.vue'
import type { FieldConfig } from '../../../components/detail/types'

/**
 * themes/default/belongs-to-many (noerdBelongsToMany): a searchable dropdown
 * writing an id array back to the screen (entangled = sent with the next action).
 */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, errors, resolved } = useField(props)

const root = ref<HTMLElement | null>(null)
const search = ref('')
const open = ref(false)
const highlightedIndex = ref(0)

onClickOutside(root, () => (open.value = false))

const options = computed(() => resolved.value.options ?? [])
const selectedIds = computed<RecordId[]>(() => (Array.isArray(model.value) ? model.value : []))

const filteredOptions = computed(() =>
    options.value.filter(
        (option) => !hasId(selectedIds.value, option.value) && String(option.label).toLowerCase().includes(search.value.toLowerCase()),
    ),
)

function getLabel(id: RecordId): string {
    return options.value.find((option) => String(option.value) === String(id))?.label ?? ''
}

function addItem(id: RecordId): void {
    if (id !== null && id !== undefined && id !== '' && !hasId(selectedIds.value, id)) {
        model.value = [...selectedIds.value, normalizeId(id)]
        search.value = ''
        highlightedIndex.value = 0
    }
}

function removeItem(id: RecordId): void {
    model.value = withoutId(selectedIds.value, id)
}

function selectHighlighted(): void {
    if (filteredOptions.value.length > 0 && highlightedIndex.value < filteredOptions.value.length) {
        addItem(filteredOptions.value[highlightedIndex.value].value)
    }
}

function moveUp(): void {
    if (highlightedIndex.value > 0) {
        highlightedIndex.value--
    }
}

function moveDown(): void {
    if (highlightedIndex.value < filteredOptions.value.length - 1) {
        highlightedIndex.value++
    }
}

function onFocus(): void {
    open.value = true
    highlightedIndex.value = 0
}

function onEscape(event: KeyboardEvent): void {
    if (open.value && filteredOptions.value.length > 0) {
        event.preventDefault()
        event.stopPropagation()
    }
    open.value = false
}
</script>

<template>
    <div ref="root">
        <InputLabel :for="name" :value="__(label)" :required="required" />

        <div class="mb-2 flex min-h-[2rem] flex-wrap gap-2">
            <span
                v-for="id in selectedIds"
                :key="String(id)"
                class="inline-flex items-center gap-1 rounded-md border border-zinc-200 bg-zinc-100 px-2 py-1 text-sm text-zinc-700"
            >
                <span>{{ getLabel(id) }}</span>
                <Button v-if="!readonly" variant="icon" icon="x-mark" type="button" :aria-label="__('Remove') + ': ' + getLabel(id)" @click="removeItem(id)" />
            </span>
            <span v-show="selectedIds.length === 0" class="py-1 text-sm text-zinc-400"> {{ __('No selection') }} </span>
        </div>

        <div v-if="!readonly" class="relative">
            <input
                :id="name"
                v-model="search"
                type="text"
                :placeholder="__('Search and add…')"
                class="focus:ring-brand-border block h-10 w-full rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white py-2 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs focus:ring-2 focus:ring-offset-2 focus:outline-none disabled:border-b-zinc-200 disabled:text-zinc-500 disabled:placeholder-zinc-400/70 disabled:shadow-none sm:text-sm"
                @focus="onFocus"
                @keydown.enter.prevent="selectHighlighted()"
                @keydown.up.prevent="moveUp()"
                @keydown.down.prevent="moveDown()"
                @keydown.esc="onEscape"
            />

            <Transition
                enter-active-class="transition ease-out duration-100"
                enter-from-class="opacity-0 scale-95"
                enter-to-class="opacity-100 scale-100"
                leave-active-class="transition ease-in duration-75"
                leave-from-class="opacity-100 scale-100"
                leave-to-class="opacity-0 scale-95"
            >
                <div v-show="open && filteredOptions.length > 0" class="absolute z-50 mt-1 max-h-60 w-full overflow-auto rounded-lg border border-zinc-200 bg-white shadow-lg">
                    <button
                        v-for="(option, index) in filteredOptions"
                        :key="String(option.value)"
                        type="button"
                        :class="highlightedIndex === index ? 'bg-zinc-100' : ''"
                        class="w-full cursor-pointer px-3 py-2 text-left text-sm text-zinc-700 hover:bg-zinc-100"
                        @click="addItem(option.value)"
                        @mouseenter="highlightedIndex = index"
                    >
                        {{ option.label }}
                    </button>
                </div>
            </Transition>

            <div
                v-show="open && search.length > 0 && filteredOptions.length === 0"
                class="absolute z-50 mt-1 w-full rounded-lg border border-zinc-200 bg-white px-3 py-2 text-sm text-zinc-500 shadow-lg"
            >
                {{ __('No results found') }}
            </div>
        </div>

        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
