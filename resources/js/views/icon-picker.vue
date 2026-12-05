<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../composables/useScreen'
import { __ } from '../runtime/i18n'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import Icon from '../components/ui/Icon.vue'
import TextInput from '../components/ui/TextInput.vue'

/** noerd::icon-picker: filtered on the server — the heroicon set is ~600 entries. */
const screen = useScreen()

const icons = computed<string[]>(() => screen.props.value.filteredIcons ?? [])
const search = computed({
    get: () => screen.state.search as string,
    set: (value: string) => screen.set('search', value, { live: true, debounce: 300 }),
})
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>{{ __('Select icon') }}</ModalTitle>
        </template>

        <div class="py-6">
            <TextInput v-model="search" type="text" autofocus :placeholder="__('Search icons')" class="mt-0" />

            <div class="mt-4 grid grid-cols-4 gap-2 sm:grid-cols-6">
                <button
                    v-for="name in icons"
                    :key="`icon-${name}`"
                    type="button"
                    :title="name"
                    class="flex cursor-pointer flex-col items-center justify-center gap-1 rounded-lg border border-transparent p-2 hover:border-gray-300 hover:bg-gray-50"
                    @click="screen.call('selectIcon', name)"
                >
                    <Icon :name="name" class="h-6 w-6 text-gray-700" />
                    <span class="w-full truncate text-center text-[10px] leading-tight text-gray-500">{{ name }}</span>
                </button>
            </div>
        </div>
    </DetailPage>
</template>
